//! Typed tools are proposals, never executable streamed fragments. Native
//! implementations are trusted Rust code; ToolPolicy is an application grant,
//! not an OS filesystem/network sandbox.
use crate::{
    limits::json_size_within, CancellationToken, ComponentVersion, Error, InvocationIdentity,
    InvocationScope, PrincipalId, Result,
};
use aw_agent_kernel::capability::{Capability, Catalog, Effect, Grant, Source, SourceKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
    future::Future,
    pin::Pin,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
        Arc, RwLock, Weak,
    },
    time::Duration,
};
#[cfg(feature = "structured-output")]
mod function;
#[cfg(feature = "typed")]
pub use function::{read, read_factory};
#[cfg(feature = "structured-output")]
pub use function::{read_factory_with_schema, read_with_schema, ReadFunction};

pub const MAX_TOOL_CALLS_PER_ROUND: usize = aw_agent_kernel::turn::MAX_BATCH;
const MAX_TOOL_SCHEMA_BYTES: usize = 64 * 1024;
pub const MAX_TOOL_ARGUMENT_BYTES: usize = 64 * 1024;
pub const MIN_TOOL_RESULT_BYTES: usize = 512;
/// Ordinary tool-result ceiling. Tools remain here unless trusted host code
/// explicitly opts into the larger Agent-only ceiling below.
pub const MAX_TOOL_RESULT_BYTES: usize = 128 * 1024;
/// Absolute model-visible ceiling for a trusted registered tool. This does not
/// widen MCP/extensions/direct ToolOutput validation by itself.
pub const MAX_AGENT_TOOL_RESULT_BYTES: usize = 256 * 1024;
pub const MAX_TRACE_BYTES: usize = 1024 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolEffect {
    Read,
    Write,
    Process,
    /// Lifecycle/input/subscription authority. This never inherits filesystem
    /// Read/Write permission and remains independently source/site granted.
    Control,
    /// Conservative default for effects whose safety is not established by
    /// the trusted host. Untrusted tool hints never downgrade Unknown to Read.
    Unknown,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
    pub effect: ToolEffect,
}
/// Versioned evidence of the exact ordered typed declarations prepared for a provider.
/// Includes host-descriptive effects; this is not a provider wire/request digest,
/// registration identity, permission or a claim that dispatch occurred.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolDeclarationEvidence {
    pub version: u32,
    pub count: u32,
    pub sha256: [u8; 32],
}

impl ToolDeclarationEvidence {
    /// Canonical object keys, original list order and the original declaration budget.
    /// Empty is explicit evidence and differs from legacy absent evidence.
    pub fn from_specs(specs: &[ToolSpec]) -> Result<Self> {
        // The original ToolRegistry admits at most 32 registrations.
        if specs.len() > 32 {
            return Err(Error::Limit("at most 32 tool declarations"));
        }
        let mut value =
            serde_json::to_value(specs).map_err(|_| Error::Protocol("invalid tool schema"))?;
        value.sort_all_objects();
        let bytes =
            serde_json::to_vec(&value).map_err(|_| Error::Protocol("invalid tool schema"))?;
        if bytes.len() > 128 * 1024 {
            return Err(Error::Limit("total tool definitions exceed 128 KiB"));
        }
        let mut hash = Sha256::new();
        hash.update(b"aw-tool-declarations-v1\0");
        hash.update((bytes.len() as u64).to_be_bytes());
        hash.update(bytes);
        let evidence = Self {
            version: 1,
            count: specs.len() as u32,
            sha256: hash.finalize().into(),
        };
        evidence.validate()?;
        Ok(evidence)
    }

    pub fn validate(&self) -> Result<()> {
        if self.version != 1 || self.count > 32 || self.sha256 == [0; 32] {
            return Err(Error::Protocol("invalid tool declaration evidence"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod declaration_evidence_tests {
    use super::*;

    fn spec(name: &str) -> ToolSpec {
        ToolSpec {
            name: name.into(),
            description: "original schema".into(),
            parameters: serde_json::json!({"type":"object","properties":{
                "a":{"type":"string"},"b":{"type":"integer"}
            }}),
            effect: ToolEffect::Read,
        }
    }

    #[test]
    fn tool_declaration_evidence_preserves_order_schema_and_host_effect() {
        let a = spec("a");
        let b = spec("b");
        let original = ToolDeclarationEvidence::from_specs(&[a.clone(), b.clone()]).unwrap();
        let mut reordered_objects = a.clone();
        reordered_objects.parameters = serde_json::from_str(
            r#"{"properties":{"b":{"type":"integer"},"a":{"type":"string"}},"type":"object"}"#,
        )
        .unwrap();
        assert_eq!(
            original,
            ToolDeclarationEvidence::from_specs(&[reordered_objects, b.clone()]).unwrap()
        );
        assert_ne!(
            original,
            ToolDeclarationEvidence::from_specs(&[b.clone(), a.clone()]).unwrap()
        );
        let mut changed = a.clone();
        changed.parameters["properties"]["a"]["type"] = "number".into();
        assert_ne!(
            original,
            ToolDeclarationEvidence::from_specs(&[changed, b.clone()]).unwrap()
        );
        let mut changed = a.clone();
        changed.description.push('!');
        assert_ne!(
            original,
            ToolDeclarationEvidence::from_specs(&[changed, b.clone()]).unwrap()
        );
        let mut changed = a;
        changed.effect = ToolEffect::Write;
        assert_ne!(
            original,
            ToolDeclarationEvidence::from_specs(&[changed, b]).unwrap()
        );
    }

    #[test]
    fn tool_declaration_evidence_keeps_original_bounds_and_rejects_unknown_versions() {
        assert!(ToolDeclarationEvidence::from_specs(&vec![spec("a"); 33]).is_err());
        let mut oversized = spec("a");
        oversized.description = "x".repeat(128 * 1024);
        assert!(ToolDeclarationEvidence::from_specs(&[oversized]).is_err());
        let evidence = ToolDeclarationEvidence::from_specs(&[]).unwrap();
        for invalid in [
            ToolDeclarationEvidence {
                version: 2,
                ..evidence
            },
            ToolDeclarationEvidence {
                count: 33,
                ..evidence
            },
            ToolDeclarationEvidence {
                sha256: [0; 32],
                ..evidence
            },
        ] {
            assert!(invalid.validate().is_err());
        }
    }

    #[test]
    fn tool_declaration_evidence_has_stable_explicit_empty_identity() {
        let evidence = ToolDeclarationEvidence::from_specs(&[]).unwrap();
        assert_eq!(evidence.version, 1);
        assert_eq!(evidence.count, 0);
        let digest: String = evidence
            .sha256
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            digest,
            "2cd5c495332b806f663784c5cf49c5155fecc972bf9b83a5bd1f2a1f8bce7d93"
        );
        let bytes = serde_json::to_vec(&Some(evidence)).unwrap();
        assert_ne!(
            bytes,
            serde_json::to_vec(&Option::<ToolDeclarationEvidence>::None).unwrap()
        );
        assert_eq!(
            serde_json::from_slice::<Option<ToolDeclarationEvidence>>(&bytes).unwrap(),
            Some(evidence)
        );
    }
}

/// Authoritative host-only approval for a transformed tool proposal. This
/// never changes Source/Effect/ToolPolicy/Envelope: those are rechecked
/// independently. No revision policy is installed by default. The host
/// must make a semantically informed authorization decision; removing JSON
/// fields is NOT universally a narrower operation.
pub trait ToolRevisionPolicy: Send + Sync {
    fn authorize(
        &self,
        original: &ToolCall,
        revised: &ToolCall,
        spec: &ToolSpec,
        source: &ToolSource,
        identity: &crate::InvocationIdentity,
    ) -> Result<()>;
}
/// Prevent a panicking host policy from unwinding across an in-flight
/// journaled Agent Turn. A policy is trusted local Rust code, not a
/// source-of-authority supplied by a model or extension.
pub(crate) fn check_revision_policy(
    policy: &dyn ToolRevisionPolicy,
    original: &ToolCall,
    revised: &ToolCall,
    spec: &ToolSpec,
    source: &ToolSource,
    identity: &crate::InvocationIdentity,
) -> Result<()> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        policy.authorize(original, revised, spec, source, identity)
    }))
    .map_err(|_| Error::Denied("host tool-revision policy panicked"))?
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}
impl ToolCall {
    pub fn validate_envelope(&self) -> Result<()> {
        self.validated_argument_bytes().map(|_| ())
    }

    pub(crate) fn validated_argument_bytes(&self) -> Result<usize> {
        aw_agent_kernel::turn::ProposedCall {
            id: &self.id,
            name: &self.name,
        }
        .validate()
        .map_err(|_| Error::Protocol("invalid tool-call ID/name"))?;
        const INVALID: Error = Error::Limit("tool arguments must be a bounded JSON object");
        if !self.arguments.is_object() {
            return Err(INVALID);
        }
        json_size_within(&self.arguments, MAX_TOOL_ARGUMENT_BYTES)
            .map_err(|_| Error::Protocol("invalid tool arguments"))?
            .ok_or(INVALID)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolOutput {
    pub content: String,
    pub is_error: bool,
    pub truncated: bool,
}
impl ToolOutput {
    const ERROR_PREFIX: &'static str = "ERROR: ";
    const TRUNCATION: &'static str = "\n[output truncated]";

    /// Exact model-visible text. Structured results keep their JSON envelope;
    /// the journal retains the original content and status separately.
    pub fn model_content(&self) -> std::borrow::Cow<'_, str> {
        if !self.is_error && !self.truncated {
            return self.content.as_str().into();
        }
        if let Ok(value @ (Value::Object(_) | Value::Array(_))) =
            serde_json::from_str(&self.content)
        {
            if !self.is_error {
                return self.content.as_str().into();
            }
            return serde_json::json!({
                "is_error":true, "truncated":self.truncated, "result":value
            })
            .to_string()
            .into();
        }
        let (prefix, suffix) = self.text_markers();
        format!("{prefix}{}{suffix}", self.content).into()
    }

    fn text_markers(&self) -> (&'static str, &'static str) {
        let prefix = if self.is_error {
            Self::ERROR_PREFIX
        } else {
            ""
        };
        let suffix = if self.truncated { Self::TRUNCATION } else { "" };
        (prefix, suffix)
    }

    /// Both the factual output and its model-visible envelope fit.
    pub fn fits_budget(&self, budget: usize) -> bool {
        let Some(remaining) = budget.checked_sub(self.content.len()) else {
            return false;
        };
        if !self.is_error && !self.truncated {
            return true;
        }
        if self.content.trim_start().starts_with(['{', '[']) {
            // Structured errors have a separate encoded envelope.
            return self.model_content().len() <= budget;
        }
        let (prefix, suffix) = self.text_markers();
        prefix.len() + suffix.len() <= remaining
    }

    /// Fit borrowed text without copying a discarded suffix. The receipt stores
    /// the prefix and a fact, never a decoration inferred from the text.
    pub fn bounded_text(content: &str, budget: usize) -> Result<Self> {
        if content.len() <= budget {
            return Ok(Self::text(content));
        }
        Self::clipped(content, false, budget)
    }

    /// Validate a complete receipt without permitting clipping, including errors.
    pub fn require_exact(&self, budget: usize) -> Result<()> {
        self.validate_with_limit(budget)?;
        if self.truncated || !self.fits_budget(budget) {
            return Err(Error::Limit(
                "complete tool receipt required within result budget",
            ));
        }
        Ok(())
    }

    /// Fit both the factual result and its model projection to the invocation budget.
    pub fn bounded(self, budget: usize) -> Result<Self> {
        if self.fits_budget(budget) {
            return Ok(self);
        }
        Self::clipped(&self.content, self.is_error, budget)
    }

    fn clipped(content: &str, is_error: bool, budget: usize) -> Result<Self> {
        const LIMIT: Error = Error::Limit("tool result cannot fit truncation metadata");
        let reserve = Self::TRUNCATION.len() + usize::from(is_error) * Self::ERROR_PREFIX.len();
        let mut end = budget.saturating_sub(reserve).min(content.len());
        while !content.is_char_boundary(end) {
            end -= 1;
        }
        // Neither split a JSON result nor turn a text prefix into a complete result.
        let json = |text: &str| serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok();
        let structured = content.trim_start().starts_with(['{', '[', '"']);
        if json(content) || (structured && json(&content[..end])) {
            for marker in [
                r#"{"truncated":true,"incomplete_reason":"output_budget","hint":"retry with smaller limit or narrower path"}"#,
                r#"{"truncated":true}"#,
            ] {
                let output = Self {
                    content: marker.into(),
                    is_error,
                    truncated: true,
                };
                if output.model_content().len() <= budget {
                    return Ok(output);
                }
            }
            return Err(LIMIT);
        }
        if budget < reserve {
            return Err(LIMIT);
        }
        Ok(Self {
            content: content[..end].into(),
            is_error,
            truncated: true,
        })
    }

    pub fn text(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: false,
            truncated: false,
        }
    }
    pub fn error(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: true,
            truncated: false,
        }
    }
    pub fn validate(&self) -> Result<()> {
        self.validate_with_limit(MAX_TOOL_RESULT_BYTES)
    }
    pub fn validate_with_limit(&self, max_bytes: usize) -> Result<()> {
        if !(MIN_TOOL_RESULT_BYTES..=MAX_AGENT_TOOL_RESULT_BYTES).contains(&max_bytes) {
            return Err(Error::Config("invalid tool result ceiling".into()));
        }
        if self.content.len() > max_bytes {
            Err(Error::Limit("tool output too large"))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
#[test]
fn clipping_a_json_number_cannot_publish_a_different_number() {
    // The number fits exactly until the error prefix is reserved.
    let number = format!("0.{}", "1".repeat(MIN_TOOL_RESULT_BYTES - 2));
    let output = ToolOutput::error(number)
        .bounded(MIN_TOOL_RESULT_BYTES)
        .unwrap();
    assert!(output.is_error && output.truncated);
    let result: Value = serde_json::from_str(&output.content).unwrap();
    assert_eq!(result["truncated"], true);
}

/// One exact portable capability predicate is shared by ToolPolicy and the
/// Actor Envelope ceiling. An envelope can only NARROW current host grants.
pub(crate) fn envelope_permits_tool(
    envelope: &aw_agent_kernel::envelope::Envelope,
    name: &str,
    source: &ToolSource,
    effect: &ToolEffect,
) -> bool {
    use aw_agent_kernel::envelope::{Access, ExactGrant};
    let effect = kernel_effect(effect);
    // Filesystem access and execution Control are orthogonal. ReadOnly blocks
    // filesystem mutation, not an independently exact-granted lifecycle/input
    // capability. Unknown remains conservative and Process keeps its own gate.
    if (envelope.spec().access == Access::ReadOnly
        && matches!(effect, Effect::Write | Effect::Unknown))
        || ((effect == Effect::Process || effect == Effect::Unknown) && !envelope.spec().process)
    {
        return false;
    }
    envelope.allows(&ExactGrant {
        name: name.to_owned(),
        kind: source.kind,
        source: source.id.clone(),
        source_epoch: source.epoch,
        effect,
    })
}
struct ExecutionOwnershipState {
    active: AtomicUsize,
    unresolved: AtomicBool,
    notify: tokio::sync::Notify,
    cancellation: CancellationToken,
}

/// Ephemeral host-issued ownership of one causal execution scope. This is
/// factual live coordination evidence only: it grants no tool, provider,
/// resource or Job authority and is never a durable Agent identity.
#[derive(Clone)]
pub struct ExecutionOwnershipScope {
    owner_ref: String,
    state: Arc<ExecutionOwnershipState>,
}

impl std::fmt::Debug for ExecutionOwnershipScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExecutionOwnershipScope")
            .field("owner_ref", &self.owner_ref)
            .field("active", &self.active())
            .field("unresolved", &self.is_unresolved())
            .finish()
    }
}

impl ExecutionOwnershipScope {
    pub fn from_trusted_host(
        owner_ref: impl Into<String>,
        cancellation: CancellationToken,
    ) -> Result<Self> {
        let owner_ref = owner_ref.into();
        if !owner_ref.starts_with('/')
            || owner_ref.len() > 2048
            || !owner_ref.is_ascii()
            || owner_ref.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid execution ownership ref"));
        }
        Ok(Self {
            owner_ref,
            state: Arc::new(ExecutionOwnershipState {
                active: AtomicUsize::new(0),
                unresolved: AtomicBool::new(false),
                notify: tokio::sync::Notify::new(),
                cancellation,
            }),
        })
    }

    pub fn owner_ref(&self) -> &str {
        &self.owner_ref
    }

    pub fn same_instance(&self, other: &Self) -> bool {
        self.owner_ref == other.owner_ref && Arc::ptr_eq(&self.state, &other.state)
    }

    pub fn acquire(&self) -> Result<ExecutionOwnershipLease> {
        self.state
            .active
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
                current.checked_add(1)
            })
            .map_err(|_| Error::Limit("execution ownership work counter exhausted"))?;
        Ok(ExecutionOwnershipLease {
            state: self.state.clone(),
            released: false,
        })
    }

    pub fn active(&self) -> usize {
        self.state.active.load(Ordering::Acquire)
    }

    pub fn mark_unresolved(&self) {
        self.state.unresolved.store(true, Ordering::Release);
        self.state.notify.notify_waiters();
    }

    pub fn is_unresolved(&self) -> bool {
        self.state.unresolved.load(Ordering::Acquire)
    }

    pub fn cancellation(&self) -> CancellationToken {
        self.state.cancellation.clone()
    }

    pub async fn wait_quiescent(&self) {
        loop {
            if self.active() == 0 {
                return;
            }
            let notified = self.state.notify.notified();
            if self.active() == 0 {
                return;
            }
            notified.await;
        }
    }
}

pub struct ExecutionOwnershipLease {
    state: Arc<ExecutionOwnershipState>,
    released: bool,
}

impl ExecutionOwnershipLease {
    pub fn release(mut self) {
        self.release_inner();
    }

    fn release_inner(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        let previous = self.state.active.fetch_sub(1, Ordering::AcqRel);
        debug_assert!(previous > 0, "execution ownership lease underflow");
        if previous <= 1 {
            self.state.notify.notify_waiters();
        }
    }
}

impl Drop for ExecutionOwnershipLease {
    fn drop(&mut self) {
        self.release_inner();
    }
}

#[derive(Clone)]
pub struct ToolContext {
    pub actor: PrincipalId,
    pub turn_id: u64,
    /// Exact host/tool-call identity. Agent dispatch uses ToolCall.id; direct
    /// host invocations must supply an explicit synthetic identity.
    pub call_id: String,
    /// Exact admitted origin/effect for this invocation. These are factual
    /// context, not additional authority.
    pub source: ToolSource,
    pub effect: ToolEffect,
    pub execution_site: String,
    pub cancellation: CancellationToken,
    /// Maximum bytes this invocation may return without host-side truncation.
    /// This is a presentation/resource ceiling, never tool authority. Composite
    /// runtimes may replace it with a separately captured semantic node budget.
    pub result_budget_bytes: usize,
    /// Exact provider/account/model identity selected and revalidated for this
    /// model round. This is evidence for a tool; it does not grant a tool the
    /// ability to select a different account/model.
    pub identity: InvocationIdentity,
    /// Exact durable Session/branch scope when the parent invocation is
    /// journaled. Memory-only callers remain unscoped.
    pub scope: Option<InvocationScope>,
    /// Stable Session-derived Agent owner. Factual routing evidence only; this
    /// does not grant access to the referenced Agent or any Job below it.
    pub execution_owner: Option<crate::AgentExecutionBinding>,
    /// Private launch budget retained by background Jobs. Never serialized.
    pub resource_domain: Option<crate::ResourceDomain>,
    /// Optional live causal owner (for example one active Graph node). Unlike
    /// the stable Agent execution owner, this is temporary work ownership and
    /// must not survive into a later independently admitted Turn.
    pub execution_scope: Option<ExecutionOwnershipScope>,
    /// Live Actor Envelope gate captured by trusted Agent dispatch. A direct
    /// SDK/host call without an Actor continues to rely on ToolPolicy.
    /// Never deserialize or synthesize this from model arguments.
    pub live_step_gate: Option<Arc<dyn crate::control::AgentStepGate>>,
}
impl ToolContext {
    /// Reject new work after this invocation or its causal owner is cancelled.
    /// Original Agent dispatch cancels its invocation token on callback exit.
    pub fn check_cancellation(&self) -> Result<()> {
        if Self::cancellation_requested(&self.cancellation, self.execution_scope.as_ref()) {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    /// Move both cancellation sources into a blocking worker without
    /// retaining the rest of the invocation or spawning a forwarding task.
    pub fn into_cancellation_check(self) -> impl Fn() -> bool + Send + Sync + 'static {
        move || Self::cancellation_requested(&self.cancellation, self.execution_scope.as_ref())
    }

    fn cancellation_requested(
        invocation: &CancellationToken,
        owner: Option<&ExecutionOwnershipScope>,
    ) -> bool {
        invocation.is_cancelled()
            || owner.is_some_and(|scope| scope.state.cancellation.is_cancelled())
    }

    /// Wait for either cancellation source without spawning a task or minting a token.
    pub async fn cancelled(&self) {
        let invocation = self.cancellation.cancelled();
        let causal = self
            .execution_scope
            .as_ref()
            .map(|scope| scope.state.cancellation.cancelled());
        tokio::pin!(invocation, causal);
        crate::cancellation::cancelled_with(invocation.as_mut(), causal.as_mut().as_pin_mut()).await
    }

    /// An auxiliary operation must pass the exact current Actor Envelope,
    /// independent of the already-authorized tool being executed. The caller
    /// must first capture its exact current ToolBindingAuthority snapshot.
    pub fn authorize_peer_tool(&self, binding: &ToolBindingSnapshot) -> Result<()> {
        self.check_cancellation()?;
        if binding.execution_site != self.execution_site {
            return Err(Error::Denied("peer tool binding execution site changed"));
        }
        if let Some(gate) = &self.live_step_gate {
            gate.allow_tool(&binding.name, &binding.source, &binding.effect)?;
            self.check_cancellation()?;
        }
        Ok(())
    }

    /// Capture the original Actor evidence before entering a Store page proof.
    /// None means direct (ungated) dispatch only; never substitutes for the
    /// caller's exact ToolBindingAuthority and Store checks.
    pub fn capture_peer_tool_observation(
        &self,
        binding: &ToolBindingSnapshot,
    ) -> Result<Option<crate::control::PeerToolObservation>> {
        self.check_cancellation()?;
        if binding.execution_site != self.execution_site {
            return Err(Error::Denied("peer tool binding execution site changed"));
        }
        let Some(gate) = &self.live_step_gate else {
            return Ok(None);
        };
        let observation = gate
            .peer_tool_observation_source()?
            .capture(self, binding)?;
        self.check_cancellation()?;
        Ok(Some(observation))
    }

    /// Short synchronous commit against the same Actor Envelope used to
    /// dispatch this call. The host must also serialize exact ToolPolicy
    /// revocation with ToolBindingAuthority::with_revalidated_binding.
    /// Cancellation is checked before admission, not after a factual commit.
    pub fn with_peer_tool_commit<T>(
        &self,
        binding: &ToolBindingSnapshot,
        commit: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.with_peer_tool_commits(&[binding], commit)
    }

    /// Conjoin the current original constructor and peer operation at one
    /// Actor Envelope commit, without reentering its runtime mutex.
    pub fn with_peer_tool_commits<T>(
        &self,
        bindings: &[&ToolBindingSnapshot],
        commit: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.check_cancellation()?;
        if bindings.is_empty()
            || bindings
                .iter()
                .any(|binding| binding.execution_site != self.execution_site)
        {
            return Err(Error::Denied("peer tool binding execution site changed"));
        }
        let Some(gate) = &self.live_step_gate else {
            // A direct SDK host has no controlled Actor, but must still hold
            // the current exact ToolBindingAuthority grant at its call site.
            return commit();
        };
        let mut operation = Some(commit);
        let mut result = None;
        let mut guarded_commit = || {
            self.check_cancellation()?;
            let operation = operation.take().ok_or(Error::Protocol(
                "Actor authority commit cannot execute more than once",
            ))?;
            result = Some(operation()?);
            Ok(())
        };
        gate.with_authorized_tool_commits(bindings, &mut guarded_commit)?;
        result.ok_or(Error::Protocol(
            "Actor authority gate returned without executing its commit",
        ))
    }

    pub fn result_budget(&self, ceiling: usize) -> Result<usize> {
        Self::clamp_budget(self.result_budget_bytes, ceiling, MAX_TOOL_RESULT_BYTES)
    }
    /// Only trusted tools with a registration-time extended ceiling can exceed the standard budget.
    pub fn extended_result_budget(&self, ceiling: usize) -> Result<usize> {
        Self::clamp_budget(
            self.result_budget_bytes,
            ceiling,
            MAX_AGENT_TOOL_RESULT_BYTES,
        )
    }
    fn clamp_budget(available: usize, ceiling: usize, maximum: usize) -> Result<usize> {
        let budget = available.min(ceiling).min(maximum);
        if budget < MIN_TOOL_RESULT_BYTES {
            Err(Error::Config(
                "tool result budget must reserve at least 512 bytes".into(),
            ))
        } else {
            Ok(budget)
        }
    }
}

pub type ToolFuture<'a> = Pin<Box<dyn Future<Output = Result<ToolOutput>> + Send + 'a>>;
/// Versioned trusted executor contract, not a tool grant. A source-gated
/// executor cannot perform a source operation before its original durable
/// Sandbox claim commits. A replaceable or fallback route must not advertise it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolClaimRoute {
    NativeSourceV1,
    ProcessSourceV1,
    NativeGraphSourceV1,
    ProcessGraphSourceV1,
}
impl ToolClaimRoute {
    pub fn is_source_graph(self) -> bool {
        matches!(self, Self::NativeGraphSourceV1 | Self::ProcessGraphSourceV1)
    }

    /// A fixed Graph constructor can authorize only its marked peer route.
    pub fn permits_graph_peer(self, peer: Self) -> bool {
        match self {
            Self::NativeGraphSourceV1 => peer == Self::NativeSourceV1,
            Self::ProcessGraphSourceV1 => {
                matches!(peer, Self::NativeSourceV1 | Self::ProcessSourceV1)
            }
            _ => false,
        }
    }
}

/// The effective call and its actual allowance, before approval or intent.
pub struct ApprovalRequest<'a> {
    pub(crate) invocation: &'a crate::InvocationContext,
    pub(crate) owner: &'a crate::AgentExecutionBinding,
    pub(crate) call: &'a ToolCall,
    pub(crate) binding: &'a ToolBindingSnapshot,
    pub(crate) result_budget_bytes: usize,
}

impl<'a> ApprovalRequest<'a> {
    pub fn invocation(&self) -> &'a crate::InvocationContext {
        self.invocation
    }
    pub fn owner(&self) -> &'a crate::AgentExecutionBinding {
        self.owner
    }
    pub fn call(&self) -> &'a ToolCall {
        self.call
    }
    pub fn binding(&self) -> &'a ToolBindingSnapshot {
        self.binding
    }
    pub fn result_budget(&self, ceiling: usize) -> Result<usize> {
        ToolContext::clamp_budget(self.result_budget_bytes, ceiling, MAX_TOOL_RESULT_BYTES)
    }
    pub fn extended_result_budget(&self, ceiling: usize) -> Result<usize> {
        ToolContext::clamp_budget(
            self.result_budget_bytes,
            ceiling,
            MAX_AGENT_TOOL_RESULT_BYTES,
        )
    }
}

/// Host authorization for one validated native call before its journal intent.
pub trait NativeToolApproval: Any + Send + Sync {
    /// Pure preflight. Bound every mandatory receipt before prompting the host.
    /// Success is not approval; recheck at effect entry.
    fn check_receipt(&self, _request: ApprovalRequest<'_>) -> Result<()> {
        Ok(())
    }

    fn approve<'a>(
        &'a self,
        invocation: &'a crate::InvocationContext,
        owner: &'a crate::AgentExecutionBinding,
        call: &'a ToolCall,
        binding: &'a ToolBindingSnapshot,
    ) -> crate::JournalFuture<'a, ()>;

    /// Consume the original dispatch only after its intent is acknowledged.
    fn execute_approved<'a>(
        &'a self,
        call: crate::NativeToolCall<'a>,
        arguments: &'a Value,
    ) -> ToolFuture<'a>;
}

// A wrapper and its first field can share an address, but not a concrete type.
pub(crate) fn same_tool(registered: &dyn Tool, candidate: &dyn Any) -> bool {
    std::ptr::addr_eq(registered, candidate) && registered.type_id() == candidate.type_id()
}

pub trait Tool: Any + Send + Sync {
    /// This registration owns resources private to one Agent incarnation.
    /// A fresh Agent must bind its own instance instead of cloning the registry.
    fn agent_private(&self) -> bool {
        false
    }

    /// Trusted, stateless local Read that may be shared by fresh specialist
    /// executions. The declaration alone never grants or upgrades a Tool.
    fn reusable_read(&self) -> bool {
        false
    }

    /// Check any independently launched private work before resident disclosure.
    fn check_resource_domain(&self, _domain: Option<&crate::ResourceDomain>) -> Result<()> {
        Ok(())
    }

    /// Explicitly separate, preflightable Read deployment. Never inferred
    /// from a missing factory or a failed Session launch.
    fn read_component(&self) -> Option<&dyn crate::resident::ReadComponent> {
        None
    }

    /// Exact compiled-in factory, not authority to perform a host operation.
    fn worker_binding(&self) -> Option<crate::resident::WorkerBinding> {
        None
    }

    /// Installed implementation yields exactly one operation via
    /// EffectPort::request before projecting its result.
    fn worker_wave(&self) -> bool {
        false
    }

    /// Additional live owner constraints (for example the installed Graph
    /// catalog). No effects or dispatch during whole-batch validation.
    fn worker_preflight(&self, _arguments: &Value) -> Result<()> {
        Ok(())
    }

    /// Single-use capability port. Only entered for an acknowledged intent;
    /// `arguments` are the owner's original proposal, never the port payload.
    fn worker_effect<'a>(
        &'a self,
        _ctx: ToolContext,
        _arguments: &'a Value,
        _request: &'a Value,
    ) -> crate::JournalFuture<'a, Value> {
        Box::pin(async { Err(Error::Denied("Tool has no worker capability port")) })
    }

    /// A journaled resident Write borrows the original dispatch. State
    /// adapters may use its scoped CAS operations. A reviewed adapter must
    /// consume its own exact approval; it cannot take this default path.
    fn worker_write<'a>(
        &'a self,
        call: crate::NativeToolCall<'a>,
        arguments: &'a Value,
        request: &'a Value,
    ) -> crate::JournalFuture<'a, Value> {
        match call.into_unreviewed_context() {
            Ok(ctx) => self.worker_effect(ctx, arguments, request),
            Err(error) => Box::pin(async move { Err(error) }),
        }
    }

    /// Enroll with `Some(self)` and refuse direct execution without the original call.
    fn native_approval(&self) -> Option<&dyn NativeToolApproval> {
        None
    }
    fn spec(&self) -> ToolSpec;
    /// Factual dispatch contract of this exact registered implementation.
    fn claim_route(&self) -> Option<ToolClaimRoute> {
        None
    }
    /// Trusted host-selected model-visible result ceiling captured at tool
    /// registration. This is resource/presentation metadata, never authority.
    fn result_ceiling_bytes(&self) -> usize {
        MAX_TOOL_RESULT_BYTES
    }
    /// Current source liveness only, never an authority grant. Once a remote
    /// source fails closed its tool can disappear from advertised specs and
    /// fails the same authorization recheck just before effect execution.
    /// Host tools default to available; ToolPolicy remains authoritative.
    fn is_available(&self) -> bool {
        true
    }
    /// Must check the complete schema and semantic constraints. Advertising a
    /// JSON schema does not validate data; untrusted tool arguments still need this.
    fn validate(&self, arguments: &Value) -> Result<()>;
    /// Conservative scheduling hint for two calls to this same trusted
    /// tool instance. Never a grant, sandbox or mutation lock.
    fn can_run_parallel(&self, _first: &Value, _second: &Value) -> bool {
        false
    }
    /// An explicit host-selected, registration-bound Read scope. Ordinary
    /// Tools have no authored invocation port.
    fn authored_read_scope(&self) -> Option<Arc<AuthoredReadScope>> {
        None
    }
    /// Called only by the original singleton dispatcher with a live scope.
    /// The borrowed port cannot escape the callback or be cloned.
    fn execute_with_read<'a>(
        &'a self,
        _ctx: ToolContext,
        _arguments: &'a Value,
        _read: &'a mut crate::agent::NativeReadPort<'_>,
    ) -> ToolFuture<'a> {
        Box::pin(async { Err(Error::Denied("authored Read dispatch unavailable")) })
    }
    /// Unreviewed journaled native Write, without a claim route or authored children.
    /// Other dispatch paths retain their original callback. A State-only Tool
    /// should refuse direct `execute` rather than mutate without this port.
    fn execute_write<'a>(
        &'a self,
        write: crate::NativeToolCall<'a>,
        arguments: &'a Value,
    ) -> ToolFuture<'a> {
        match write.into_unreviewed_context() {
            Ok(context) => self.execute(context, arguments),
            Err(error) => Box::pin(async move { Err(error) }),
        }
    }
    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a>;
}
/// A trusted tool's scheduling hint is still untrusted computation over
/// model arguments. Panics conservatively become a serialization barrier.
pub(crate) fn guarded_parallel_hint(tool: &dyn Tool, first: &Value, second: &Value) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        tool.can_run_parallel(first, second)
    }))
    .unwrap_or(false)
}
/// Host-controlled tool origin. An external source revision must be minted by
/// the trusted registry owner; a server-reported version string is not authority.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolBindingSnapshot {
    pub name: String,
    pub registry_revision: u64,
    /// Host-minted generation of the effective registry+policy publication.
    /// Revoke/regrant always advances this so stale prepared work cannot regain
    /// authority merely because the same source/effect is visible again.
    pub authority_revision: u64,
    pub source: ToolSource,
    pub effect: ToolEffect,
    pub claim_route: Option<ToolClaimRoute>,
    pub execution_site: String,
}

/// One host-selected Tool grant, pinned to its actor and process-local issuer.
/// Equal portable binding fields from another Agent are not interchangeable.
#[derive(Clone, Debug)]
pub struct CapturedToolGrant {
    issuer: WeakToolBindingAuthority,
    registration: Weak<RegisteredTool>,
    actor: PrincipalId,
    binding: ToolBindingSnapshot,
}

impl CapturedToolGrant {
    pub fn capture(
        authority: &ToolBindingAuthority,
        actor: &PrincipalId,
        name: &str,
    ) -> Result<Self> {
        let view = authority.view()?;
        let entry = view.permitted_entry(actor, name)?;
        Ok(Self {
            registration: Arc::downgrade(entry),
            binding: view.snapshot_of(actor, entry)?,
            issuer: authority.downgrade(),
            actor: actor.clone(),
        })
    }

    pub fn actor(&self) -> &PrincipalId {
        &self.actor
    }

    pub fn binding(&self) -> &ToolBindingSnapshot {
        &self.binding
    }

    /// Inspect the originally captured grant without retaining its issuer.
    /// Dispatch must still verify its actual authority, Actor and registration.
    pub(crate) fn revalidate(&self) -> Result<()> {
        self.with_revalidated_binding(&self.issuer.upgrade()?, &self.actor, || Ok(()))
    }

    pub(crate) fn require_registration(&self, registry: &ToolRegistry) -> Result<()> {
        if registry
            .tools
            .get(&self.binding.name)
            .is_some_and(|entry| self.registration.as_ptr() == Arc::as_ptr(entry))
        {
            Ok(())
        } else {
            Err(Error::Denied(
                "Tool grant registration differs from dispatch",
            ))
        }
    }

    /// Short synchronous owner commit; never await or reenter the authority.
    pub fn with_revalidated_binding<T>(
        &self,
        authority: &ToolBindingAuthority,
        actor: &PrincipalId,
        commit: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        if actor != &self.actor || !self.issuer.belongs_to(authority) {
            return Err(Error::Denied(
                "Tool grant actor or issuing authority changed",
            ));
        }
        authority.with_revalidated_binding(actor, &self.binding, commit)
    }
}

/// Exact grant snapshot for a host capability that is intentionally not in the
/// model-visible ToolRegistry. It carries the same revoke/regrant generation
/// fence as a ToolBindingSnapshot, but has no registry revision because no
/// model tool is advertised.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCapabilitySnapshot {
    pub name: String,
    pub authority_revision: u64,
    pub source: ToolSource,
    pub effect: ToolEffect,
    pub execution_site: String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ToolSource {
    pub kind: SourceKind,
    pub id: String,
    pub epoch: u64,
}
impl ToolSource {
    pub fn new(kind: SourceKind, id: impl Into<String>, epoch: u64) -> Result<Self> {
        let value = Self {
            kind,
            id: id.into(),
            epoch,
        };
        value.as_kernel()?;
        Ok(value)
    }
    pub fn trusted_host() -> Self {
        Self {
            kind: SourceKind::Host,
            id: "trusted-host".into(),
            epoch: 1,
        }
    }
    pub(crate) fn is_trusted_host(&self) -> bool {
        self.kind == SourceKind::Host && self.id == "trusted-host" && self.epoch == 1
    }
    pub fn kind_label(&self) -> &'static str {
        match self.kind {
            SourceKind::Host => "host",
            SourceKind::Mcp => "mcp",
            SourceKind::Extension => "extension",
        }
    }
    fn as_kernel(&self) -> Result<Source<'_>> {
        Source::new(self.kind, &self.id, self.epoch)
            .map_err(|_| Error::Config("invalid tool source identity or epoch".into()))
    }
}
pub(crate) fn kernel_effect(effect: &ToolEffect) -> Effect {
    match effect {
        ToolEffect::Read => Effect::Read,
        ToolEffect::Write => Effect::Write,
        ToolEffect::Process => Effect::Process,
        ToolEffect::Control => Effect::Control,
        ToolEffect::Unknown => Effect::Unknown,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ExactToolGrant {
    name: String,
    source: ToolSource,
    effect: Effect,
    site: String,
}
impl ExactToolGrant {
    fn permits(&self, actor: &str, site: &str, cap: &Capability<'_>) -> bool {
        let descriptor = Capability::new(
            &self.name,
            match self.source.as_kernel() {
                Ok(source) => source,
                Err(_) => return false,
            },
            self.effect,
        );
        descriptor
            .ok()
            .and_then(|capability| Grant::new(actor, &self.site, capability).ok())
            .is_some_and(|grant| grant.permits(actor, site, cap))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolParallelism {
    pub max_parallel_reads: usize,
    pub allow_parallel_shell: bool,
    pub max_parallel_shell: usize,
}
impl Default for ToolParallelism {
    fn default() -> Self {
        Self {
            max_parallel_reads: aw_agent_kernel::turn::DEFAULT_PARALLEL_READS,
            allow_parallel_shell: true,
            max_parallel_shell: aw_agent_kernel::turn::DEFAULT_PARALLEL_BASH,
        }
    }
}
impl ToolParallelism {
    pub fn validate(self) -> Result<Self> {
        if !(1..=aw_agent_kernel::turn::MAX_READ_WAVE).contains(&self.max_parallel_reads)
            || !(1..=aw_agent_kernel::turn::MAX_READ_WAVE).contains(&self.max_parallel_shell)
        {
            return Err(Error::Config(
                "tool parallel ceilings must be within 1..=128".into(),
            ));
        }
        Ok(self)
    }
}

/// Host-runtime listener for bounded tool-policy resource changes. This is
/// coordination only: it cannot mint grants, change tool sources, or create
/// invocation scope. Validation is two-phase so a rejected update leaves every
/// runtime and the Agent policy unchanged.
pub trait ToolPolicyLifecycle: Send + Sync {
    fn validate_parallelism(&self, _next: ToolParallelism) -> Result<()> {
        Ok(())
    }

    /// Called only after every listener accepted the snapshot. Implementations
    /// must make this a non-failing local publication.
    fn apply_parallelism(&self, _next: ToolParallelism) {}
}

#[derive(Clone, Debug)]
pub struct ToolPolicy {
    pub execution_site: String,
    /// Exact host-issued grants for every origin including built-in Host tools.
    pub source_grants: BTreeMap<PrincipalId, BTreeSet<ExactToolGrant>>,
    pub max_model_rounds: u32,
    pub max_tool_calls: u32,
    /// Read wave size is host-selectable, default 16, hard resource bound 128.
    /// Advisory remote readOnlyHint never changes the actual effect type.
    pub max_parallel_reads: usize,
    /// The model may select concurrent already-granted trusted Bash via
    /// parallel=true; the host may enforce serial execution at any time.
    /// Granting Bash execution itself remains a distinct ToolPolicy decision.
    pub allow_parallel_bash: bool,
    pub max_parallel_bash: usize,
    pub timeout: Duration,
}
impl Default for ToolPolicy {
    fn default() -> Self {
        Self {
            execution_site: "local".into(),
            source_grants: BTreeMap::new(),
            max_model_rounds: 8,
            max_tool_calls: aw_agent_kernel::turn::MAX_CALLS,
            max_parallel_reads: ToolParallelism::default().max_parallel_reads,
            allow_parallel_bash: ToolParallelism::default().allow_parallel_shell,
            max_parallel_bash: ToolParallelism::default().max_parallel_shell,
            timeout: Duration::from_secs(30),
        }
    }
}
impl ToolPolicy {
    pub fn has_grants(&self) -> bool {
        self.source_grants.values().any(|grants| !grants.is_empty())
    }

    pub fn parallelism(&self) -> ToolParallelism {
        ToolParallelism {
            max_parallel_reads: self.max_parallel_reads,
            allow_parallel_shell: self.allow_parallel_bash,
            max_parallel_shell: self.max_parallel_bash,
        }
    }

    pub(crate) fn set_parallelism(&mut self, value: ToolParallelism) {
        self.max_parallel_reads = value.max_parallel_reads;
        self.allow_parallel_bash = value.allow_parallel_shell;
        self.max_parallel_bash = value.max_parallel_shell;
    }

    /// Trusted host only: a built-in tool's cached name and effect are
    /// granted through the *same* source-bound predicate as MCP/extensions.
    /// A name by itself cannot authorize anything.
    pub fn permit_host(
        &mut self,
        actor: PrincipalId,
        name: &str,
        effect: &ToolEffect,
    ) -> Result<()> {
        self.permit_source(actor, name, &ToolSource::trusted_host(), effect)
    }
    /// Called only by a trusted host after intentional actor authorization.
    /// No registration, MCP hint or model proposal can issue this grant.
    pub fn permit_source(
        &mut self,
        actor: PrincipalId,
        name: &str,
        source: &ToolSource,
        effect: &ToolEffect,
    ) -> Result<()> {
        let descriptor = Capability::new(name, source.as_kernel()?, kernel_effect(effect))
            .map_err(|_| Error::Config("invalid scoped tool capability".into()))?;
        Grant::new(actor.as_str(), &self.execution_site, descriptor)
            .map_err(|_| Error::Config("invalid scoped tool grant identity/site".into()))?;
        self.source_grants
            .entry(actor)
            .or_default()
            .insert(ExactToolGrant {
                name: name.into(),
                source: source.clone(),
                effect: descriptor.effect,
                site: self.execution_site.clone(),
            });
        Ok(())
    }
    pub(crate) fn permit_registered_source(
        &mut self,
        registry: &ToolRegistry,
        actor: PrincipalId,
        name: &str,
        expected: &ToolSource,
    ) -> Result<()> {
        let registered = registry
            .tools
            .get(name)
            .ok_or(Error::Denied("tool not registered"))?;
        if &registered.source != expected || expected.kind == SourceKind::Host {
            return Err(Error::Denied(
                "registered tool origin/epoch does not match grant",
            ));
        }
        self.permit_source(actor, name, &registered.source, &registered.spec.effect)
    }
    pub fn revoke_source(&mut self, actor: &PrincipalId, name: &str, source: &ToolSource) {
        if let Some(grants) = self.source_grants.get_mut(actor) {
            grants.retain(|grant| grant.name != name || grant.source != *source);
        }
    }
    fn allows_registration(&self, actor: &PrincipalId, registered: &RegisteredTool) -> bool {
        let cap = match registered.capability() {
            Ok(cap) => cap,
            Err(_) => return false,
        };
        self.source_grants.get(actor).is_some_and(|grants| {
            grants
                .iter()
                .any(|grant| grant.permits(actor.as_str(), &self.execution_site, &cap))
        })
    }
    pub(crate) fn validate(&self) -> Result<()> {
        if self.max_model_rounds == 0
            || self.max_model_rounds > 32
            || self.max_tool_calls > 128
            || !(1..=aw_agent_kernel::turn::MAX_READ_WAVE).contains(&self.max_parallel_reads)
            || !(1..=aw_agent_kernel::turn::MAX_READ_WAVE).contains(&self.max_parallel_bash)
            || self.timeout.is_zero()
            || self.timeout > Duration::from_secs(600)
        {
            return Err(Error::Config("invalid bounded tool policy".into()));
        }
        if self.execution_site.is_empty()
            || self.execution_site.len() > 128
            || self.execution_site.chars().any(char::is_control)
        {
            return Err(Error::Config("invalid tool executor label".into()));
        }
        Ok(())
    }
}

pub(crate) struct RegisteredTool {
    definition: CapturedTool,
    registered_revision: u64,
}
impl std::ops::Deref for RegisteredTool {
    type Target = CapturedTool;
    fn deref(&self) -> &CapturedTool {
        &self.definition
    }
}

/// Selected at whole-batch preflight. Only ordinary calls can enter a wave.
#[derive(Clone)]
pub(crate) enum NativeDispatch<'a> {
    #[cfg(feature = "realtime")]
    Guide(Arc<crate::realtime::Mark>),
    Specialist(Arc<crate::agent::specialist::Prepared>),
    Component(Arc<dyn crate::resident::PreparedRead>),
    Ordinary,
    Reviewed(&'a dyn NativeToolApproval),
    Authored(Arc<AuthoredReadScope>),
}

/// Immutable metadata captured once before catalog publication or binding.
pub(crate) struct CapturedTool {
    pub(crate) tool: Arc<dyn Tool>,
    pub(crate) spec: ToolSpec,
    pub(crate) source: ToolSource,
    pub(crate) local_id: Option<Box<str>>,
    result_ceiling_bytes: usize,
    component_version: Option<ComponentVersion>,
    claim_route: Option<ToolClaimRoute>,
    pub(crate) requires_native_approval: bool,
}
impl RegisteredTool {
    fn pinned_tool(&self) -> Option<(&ToolSource, &ComponentVersion)> {
        Some((&self.source, self.component_version.as_ref()?))
    }

    fn allowed(&self, actor: &PrincipalId, policy: &ToolPolicy) -> bool {
        self.tool.is_available() && policy.allows_registration(actor, self)
    }
}
impl CapturedTool {
    fn approval(tool: &dyn Tool) -> Result<Option<&dyn NativeToolApproval>> {
        let approval = tool.native_approval();
        if approval.is_some_and(|port| !same_tool(tool, port)) {
            return Err(Error::Denied("approval differs from registered Tool"));
        }
        Ok(approval)
    }

    pub(crate) fn native_dispatch(&self) -> Result<NativeDispatch<'_>> {
        let approval = Self::approval(self.tool.as_ref())?;
        if approval.is_some() != self.requires_native_approval {
            return Err(Error::Denied("registered native approval changed"));
        }
        let scope = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.tool.authored_read_scope()
        }))
        .map_err(|_| Error::Denied("authored Read scope panicked"))?;
        match (approval, scope) {
            (None, None) => Ok(NativeDispatch::Ordinary),
            (Some(port), None) => Ok(NativeDispatch::Reviewed(port)),
            (None, Some(scope)) => Ok(NativeDispatch::Authored(scope)),
            (Some(_), Some(_)) => Err(Error::Denied("reviewed Tool cannot author Reads")),
        }
    }

    fn capability(&self) -> Result<Capability<'_>> {
        Capability::new(
            &self.spec.name,
            self.source.as_kernel()?,
            kernel_effect(&self.spec.effect),
        )
        .map_err(|_| Error::Config("invalid registered tool capability".into()))
    }
    pub(crate) fn capture(
        tool: Arc<dyn Tool>,
        source: ToolSource,
        component_version: Option<ComponentVersion>,
    ) -> Result<Self> {
        #[cfg(feature = "realtime")]
        if !source.is_trusted_host() && crate::realtime::Guide::is(tool.as_ref()) {
            return Err(Error::Denied("guide requires local host registration"));
        }
        #[cfg(feature = "structured-output")]
        if !source.is_trusted_host()
            && tool.as_ref().type_id() == std::any::TypeId::of::<function::Factory>()
        {
            return Err(Error::Denied(
                "Read factory requires local host registration",
            ));
        }
        let spec = tool.spec();
        let claim_route = tool.claim_route();
        let requires_native_approval = Self::approval(tool.as_ref())?.is_some();
        if requires_native_approval
            && (!source.is_trusted_host()
                || !matches!(spec.effect, ToolEffect::Write | ToolEffect::Process)
                || claim_route.is_some())
        {
            return Err(Error::Denied(
                "approval requires a trusted native Write or Process",
            ));
        }
        if claim_route.is_some()
            && (!source.is_trusted_host()
                || !matches!(
                    (claim_route, &spec.effect),
                    (
                        Some(ToolClaimRoute::NativeSourceV1),
                        ToolEffect::Read | ToolEffect::Write
                    ) | (Some(ToolClaimRoute::ProcessSourceV1), ToolEffect::Process)
                        | (
                            Some(
                                ToolClaimRoute::NativeGraphSourceV1
                                    | ToolClaimRoute::ProcessGraphSourceV1
                            ),
                            ToolEffect::Control
                        )
                )
                || (claim_route.is_some_and(ToolClaimRoute::is_source_graph)
                    && spec.name != "batch"))
        {
            return Err(Error::Denied(
                "claim-gated route requires its exact trusted effect",
            ));
        }
        let result_ceiling_bytes = tool.result_ceiling_bytes();
        let max_result_ceiling = if source.kind == SourceKind::Host {
            MAX_AGENT_TOOL_RESULT_BYTES
        } else {
            MAX_TOOL_RESULT_BYTES
        };
        if !(MIN_TOOL_RESULT_BYTES..=max_result_ceiling).contains(&result_ceiling_bytes) {
            return Err(Error::Config(
                "invalid registered tool result ceiling".into(),
            ));
        }
        Capability::new(&spec.name, source.as_kernel()?, kernel_effect(&spec.effect))
            .map_err(|_| Error::Config("invalid tool definition or source".into()))?;
        if spec.description.len() > 8192 || !spec.parameters.is_object() {
            return Err(Error::Config("invalid tool definition".into()));
        }
        json_size_within(&spec.parameters, MAX_TOOL_SCHEMA_BYTES)
            .map_err(|_| Error::Config("invalid tool schema".into()))?
            .ok_or(Error::Limit("tool schema too large"))?;
        Ok(Self {
            tool,
            spec,
            source,
            local_id: None,
            result_ceiling_bytes,
            component_version,
            claim_route,
            requires_native_approval,
        })
    }
}

#[derive(Clone, Default)]
pub struct ToolRegistry {
    pub(crate) specialists: usize,
    // The exact factory registration stays pinned in `tools`. Only the local
    // handler changes on a new execution identity, not on policy publication.
    #[cfg(feature = "structured-output")]
    instances: BTreeMap<String, Arc<dyn Tool>>,
    pub(crate) tools: BTreeMap<String, Arc<RegisteredTool>>,
    revision: u64,
}
impl ToolRegistry {
    pub fn register(&mut self, tool: Arc<dyn Tool>) -> Result<()> {
        self.register_from(tool, ToolSource::trusted_host())
    }
    /// Trusted host registration with explicit origin. No grant is created.
    pub fn register_from(&mut self, tool: Arc<dyn Tool>, source: ToolSource) -> Result<()> {
        self.register_with_name(tool, source, None).map(|_| ())
    }
    pub(crate) fn register_with_name(
        &mut self,
        tool: Arc<dyn Tool>,
        source: ToolSource,
        component_version: Option<ComponentVersion>,
    ) -> Result<String> {
        Ok(self
            .insert_captured(CapturedTool::capture(tool, source, component_version)?)?
            .spec
            .name
            .clone())
    }
    pub(crate) fn insert_captured(
        &mut self,
        definition: CapturedTool,
    ) -> Result<Arc<RegisteredTool>> {
        let revision = self.check_insert(&definition)?;
        let entry = Arc::new(RegisteredTool {
            definition,
            registered_revision: revision,
        });
        self.insert_checked(entry.clone(), revision);
        Ok(entry)
    }
    pub(crate) fn bind_entry(&mut self, entry: Arc<RegisteredTool>) -> Result<()> {
        let revision = self.check_insert(&entry)?;
        self.insert_checked(entry, revision);
        Ok(())
    }
    fn next_revision(&self) -> Result<u64> {
        self.revision
            .checked_add(1)
            .ok_or(Error::Limit("tool registry revisions exhausted"))
    }
    pub(crate) fn remove_catalog_entry(&mut self, name: &str) -> Result<()> {
        let next = self.next_revision()?;
        let removed = self
            .tools
            .remove(name)
            .ok_or(Error::Unavailable("native Tool not in catalog"))?;
        #[cfg(feature = "structured-output")]
        self.instances.remove(name);
        self.specialists -= usize::from(
            removed.tool.as_ref().type_id() == std::any::TypeId::of::<crate::Specialist>(),
        );
        self.revision = next;
        Ok(())
    }
    fn check_insert(&self, definition: &CapturedTool) -> Result<u64> {
        if self.tools.len() >= 32 {
            return Err(Error::Config("at most 32 registered tools".into()));
        }
        let next_revision = self.next_revision()?;
        let existing = self
            .tools
            .values()
            .map(|entry| entry.capability())
            .collect::<Result<Vec<_>>>()?;
        let mut descriptors = existing;
        descriptors.push(definition.capability()?);
        Catalog::new(next_revision, &descriptors).map_err(|e| match e {
            aw_agent_kernel::capability::Error::DuplicateCapability => {
                Error::Config("tool names must be unique across all origins".into())
            }
            _ => Error::Config("invalid tool registry snapshot".into()),
        })?;
        Ok(next_revision)
    }
    fn insert_checked(&mut self, entry: Arc<RegisteredTool>, revision: u64) {
        self.revision = revision.max(entry.registered_revision);
        self.specialists += usize::from(
            entry.tool.as_ref().type_id() == std::any::TypeId::of::<crate::Specialist>(),
        );
        #[cfg(feature = "structured-output")]
        if let Some(factory) = (entry.tool.as_ref() as &dyn Any).downcast_ref::<function::Factory>()
        {
            self.instances
                .insert(entry.spec.name.clone(), (factory.bind)());
        }
        self.tools.insert(entry.spec.name.clone(), entry);
    }
    pub(crate) fn fresh(&self) -> Self {
        #[cfg(feature = "structured-output")]
        if !self.instances.is_empty() {
            let mut fresh = Self::default();
            for entry in self.tools.values() {
                fresh.insert_checked(entry.clone(), self.revision);
            }
            return fresh;
        }
        self.clone()
    }
    pub(crate) fn implementation<'a>(&'a self, definition: &'a CapturedTool) -> &'a Arc<dyn Tool> {
        #[cfg(feature = "structured-output")]
        if let Some(instance) = self.instances.get(&definition.spec.name) {
            return instance;
        }
        &definition.tool
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    fn binding_revision(&self, name: &str) -> Option<u64> {
        self.tools.get(name).map(|item| item.registered_revision)
    }
    pub fn visible(&self, actor: &PrincipalId, policy: &ToolPolicy) -> Vec<ToolSpec> {
        self.visible_selected(actor, policy, None, u32::MAX)
    }

    pub(crate) fn visible_selected(
        &self,
        actor: &PrincipalId,
        policy: &ToolPolicy,
        selection: Option<&ToolSelection>,
        visible_mask: u32,
    ) -> Vec<ToolSpec> {
        self.tools
            .values()
            .enumerate()
            .filter(|(index, item)| {
                visible_mask & (1u32 << index) != 0
                    && selection.is_none_or(|selected| selected.contains(&item.spec.name))
                    && item.allowed(actor, policy)
            })
            .map(|(_, item)| item.spec.clone())
            .collect()
    }
    pub fn allows(&self, actor: &PrincipalId, policy: &ToolPolicy, name: &str) -> bool {
        self.tools
            .get(name)
            .is_some_and(|item| item.allowed(actor, policy))
    }
    /// Every actual tool admission, dispatch and post-effect disclosure must
    /// recheck BOTH the trusted current ToolPolicy and the Actor Envelope.
    /// A previously unavailable MCP/extension tool becoming live after Turn
    /// admission must NOT inherit a different Actor's Envelope or grant.
    pub(crate) fn allows_bound(
        &self,
        actor: &PrincipalId,
        policy: &ToolPolicy,
        name: &str,
        gate: Option<&dyn crate::control::AgentStepGate>,
    ) -> bool {
        self.tools.get(name).is_some_and(|item| {
            item.allowed(actor, policy)
                && gate.is_none_or(|g| g.allow_tool(name, &item.source, &item.spec.effect).is_ok())
        })
    }
    pub(crate) fn pinned_tool(&self, name: &str) -> Option<(&ToolSource, &ComponentVersion)> {
        self.tools.get(name)?.pinned_tool()
    }
    pub fn source_of(&self, name: &str) -> Option<&ToolSource> {
        self.tools.get(name).map(|item| &item.source)
    }
    pub(crate) fn claim_route_of(&self, name: &str) -> Option<ToolClaimRoute> {
        self.tools.get(name).and_then(|item| item.claim_route)
    }
    pub fn effect_of(&self, name: &str) -> Option<&ToolEffect> {
        self.tools.get(name).map(|item| &item.spec.effect)
    }
    pub(crate) fn result_ceiling_of(&self, name: &str) -> Option<usize> {
        self.tools.get(name).map(|item| item.result_ceiling_bytes)
    }
    /// Always use the exact spec captured when the tool was admitted. A tool
    /// implementation cannot change its effect/schema by later mutating spec().
    pub(crate) fn get(&self, name: &str) -> Option<&CapturedTool> {
        self.tools.get(name).map(|entry| &entry.definition)
    }
}

/// A native request for a Read Tool with an existing encoded call contract.
/// The codec supplies only the original Tool arguments, never an ID, receipt,
/// grant or implementation. Pure native components do not need this codec.
pub trait AuthoredReadRequest {
    const TOOL_NAME: &'static str;
    /// Inert encoding only. The selected Tool still validates the full object.
    fn into_arguments(self) -> Result<Value>;
}

/// Explicit native read-call scope. Weak registration pins avoid cycles when
/// Tools retain scopes; neither discovery nor this selection grants effects.
pub struct AuthoredReadScope {
    authority: WeakToolBindingAuthority,
    parent: String,
    parent_registration: Weak<RegisteredTool>,
    targets: Box<[(String, Weak<RegisteredTool>)]>,
    max_calls: u32,
}
impl AuthoredReadScope {
    /// First explicitly selected target; retained for singleton callers.
    /// Dispatch always requires an exact name, even for a singleton.
    pub fn target(&self) -> &str {
        &self.targets[0].0
    }

    pub fn targets(&self) -> impl ExactSizeIterator<Item = &str> + '_ {
        self.targets.iter().map(|(name, _)| name.as_str())
    }

    /// Ceiling on admitted children per parent callback, not additional Turn capacity.
    pub fn max_calls(&self) -> u32 {
        self.max_calls
    }

    pub(crate) fn validate_for(
        &self,
        authority: &ToolBindingAuthority,
        registry: &ToolRegistry,
        parent: &str,
    ) -> Result<()> {
        if !self.authority.belongs_to(authority)
            || self.parent != parent
            || registry
                .tools
                .get(parent)
                .is_none_or(|entry| self.parent_registration.as_ptr() != Arc::as_ptr(entry))
            || self.targets.iter().any(|(name, registration)| {
                registry
                    .tools
                    .get(name)
                    .is_none_or(|entry| registration.as_ptr() != Arc::as_ptr(entry))
            })
        {
            return Err(Error::Denied(
                "authored Read scope does not match original registrations",
            ));
        }
        Ok(())
    }
}

/// Immutable model declaration over exact original registered Tools.
/// Captures cached definitions and weak owner identity, never availability or grants.
/// Omission changes neither registration, callability nor native retirement.
#[derive(Clone)]
pub struct ToolSelection {
    entries: BTreeMap<String, Arc<RegisteredTool>>,
    authority: WeakToolBindingAuthority,
}

impl std::fmt::Debug for ToolSelection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolSelection")
            .field("names", &self.entries.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl ToolSelection {
    pub(crate) fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    /// Borrow the selected names in canonical order without copying schemas.
    pub fn names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// Cached schemas in canonical name order; no Tool method is invoked.
    pub fn specs(&self) -> Vec<ToolSpec> {
        self.entries
            .values()
            .map(|entry| entry.spec.clone())
            .collect()
    }

    /// Original source and host-issued pin for a selected, versioned Tool.
    /// Cached metadata only; neither liveness nor permission to invoke.
    pub fn pinned_tool(&self, name: &str) -> Option<(&ToolSource, &ComponentVersion)> {
        self.entries.get(name)?.pinned_tool()
    }

    /// Original member ID, independent of a host-qualified model name.
    pub fn definition_id(&self, name: &str) -> Option<&str> {
        let entry = self.entries.get(name)?;
        Some(entry.local_id.as_deref().unwrap_or(&entry.spec.name))
    }

    fn validate_registry(&self, registry: &ToolRegistry) -> Result<()> {
        for (name, selected) in &self.entries {
            if !registry
                .tools
                .get(name)
                .is_some_and(|current| Arc::ptr_eq(current, selected))
            {
                return Err(Error::Denied("selected Tool registration changed"));
            }
        }
        Ok(())
    }

    /// Check the original owner and exact registrations without callbacks or grants.
    pub fn revalidate(&self) -> Result<()> {
        let authority = self.authority.upgrade()?;
        let view = authority
            .inner
            .view
            .read()
            .map_err(|_| Error::Denied("tool binding authority poisoned"))?;
        self.validate_registry(&view.registry)
    }

    pub(crate) fn validate_for(
        &self,
        authority: &ToolBindingAuthority,
        registry: &ToolRegistry,
    ) -> Result<()> {
        if !self.authority.belongs_to(authority) {
            return Err(Error::Denied(
                "Tool selection belongs to another authority owner",
            ));
        }
        self.validate_registry(registry)?;
        self.revalidate()
    }
}

/// Host-authorized scope for native Prompt visibility restriction.
/// Distinct from metadata inspection; no Tool invocation grant is captured.
#[derive(Clone, Debug)]
pub struct ToolVisibilityScope {
    selection: ToolSelection,
}

impl ToolVisibilityScope {
    /// Compare the original owner and registrations, not just model names.
    /// This is not a liveness check or permission to apply a restriction.
    pub fn matches_selection(&self, selection: &ToolSelection) -> bool {
        let original = &self.selection;
        Weak::ptr_eq(&original.authority.inner, &selection.authority.inner)
            && original.entries.len() == selection.entries.len()
            && original
                .entries
                .values()
                .zip(selection.entries.values())
                .all(|(a, b)| Arc::ptr_eq(a, b))
    }

    pub(crate) fn validate_for(
        &self,
        authority: &ToolBindingAuthority,
        registry: &ToolRegistry,
    ) -> Result<()> {
        self.selection.validate_for(authority, registry)
    }
}

/// One original Prompt preparation; bits follow its immutable registry order.
#[derive(Debug)]
pub(crate) struct NativeToolVisibilityState {
    mask: AtomicU32,
}

impl Default for NativeToolVisibilityState {
    fn default() -> Self {
        Self::new(u32::MAX)
    }
}

impl NativeToolVisibilityState {
    pub(crate) fn new(mask: u32) -> Self {
        Self {
            mask: AtomicU32::new(mask),
        }
    }

    pub(crate) fn mask(&self) -> u32 {
        self.mask.load(Ordering::Acquire)
    }

    pub(crate) fn allowed_mask(registry: &ToolRegistry, names: Option<&[String]>) -> Result<u32> {
        let Some(names) = names else {
            return Ok(u32::MAX);
        };
        if names.len() > u32::BITS as usize {
            return Err(Error::Limit("at most 32 allowed tools"));
        }
        let mut mask = 0;
        for (index, name) in names.iter().enumerate() {
            if !aw_agent_kernel::capability::valid_name(name) {
                return Err(Error::Config("invalid allowed tool name".into()));
            }
            if names[..index].contains(name) {
                return Err(Error::Conflict("duplicate allowed tool name"));
            }
            mask |= Self::bit(registry, name).unwrap_or(0);
        }
        Ok(mask)
    }

    fn bit(registry: &ToolRegistry, name: &str) -> Option<u32> {
        registry
            .tools
            .keys()
            .position(|candidate| candidate == name)
            .and_then(|index| 1u32.checked_shl(index as u32))
    }

    pub fn contains(&self, registry: &ToolRegistry, name: &str) -> bool {
        Self::bit(registry, name).is_some_and(|bit| self.mask() & bit != 0)
    }
}

/// Borrowed original declaration boundary; only Prompt can restrict visibility.
#[derive(Clone, Copy)]
pub(crate) enum NativeToolDeclarations<'a> {
    Prompt {
        selected: Option<&'a ToolSelection>,
        visibility: Option<&'a NativeToolVisibilityState>,
    },
    Invocation(&'a [ToolSpec]),
}

impl NativeToolDeclarations<'_> {
    fn contains(self, registry: &ToolRegistry, name: &str) -> bool {
        match self {
            Self::Prompt {
                selected,
                visibility,
            } => {
                selected.is_none_or(|selection| selection.entries.contains_key(name))
                    && visibility.is_none_or(|state| state.contains(registry, name))
            }
            Self::Invocation(declared) => declared.iter().any(|spec| spec.name == name),
        }
    }
}

/// Callback-borrowed permission to hide Tools within an exact host scope.
/// Restrictions compose monotonically for this Prompt; fresh preparation resets them.
#[derive(Clone, Copy)]
pub struct NativeToolVisibility<'a> {
    inspection: NativeToolInspection<'a>,
    state: &'a NativeToolVisibilityState,
}

impl std::fmt::Debug for NativeToolVisibility<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeToolVisibility")
            .finish_non_exhaustive()
    }
}

impl NativeToolVisibility<'_> {
    /// Both capabilities must originate from one Prompt preparation and
    /// cover the same registrations. Equal Actors or names alone do not suffice.
    pub fn matches_inspection(&self, inspection: NativeToolInspection<'_>) -> bool {
        matches!(
            inspection.declarations,
            NativeToolDeclarations::Prompt { visibility: Some(state), .. }
                if std::ptr::eq(state, self.state)
        ) && std::ptr::eq(inspection.registry, self.inspection.registry)
            && inspection.actor == self.inspection.actor
            && inspection.scope.names().eq(self.inspection.scope.names())
    }

    /// Retain these currently visible, callable names within this scope.
    /// Other scoped Tools are hidden; Tools outside the scope remain unchanged.
    /// Invalid requests leave visibility unchanged; earlier restrictions cannot be restored.
    pub fn restrict_visible(&self, names: &[&str]) -> Result<()> {
        if names.len() > 32 {
            return Err(Error::Limit("at most 32 visible tools"));
        }
        let inspection = self.inspection;
        let NativeToolDeclarations::Prompt { selected, .. } = inspection.declarations else {
            return Err(Error::Denied("native Tool visibility is unavailable"));
        };
        let mut requested = 0u32;
        for name in names {
            if !inspection.scope.entries.contains_key(*name) {
                return Err(Error::Denied("Tool is outside visibility scope"));
            }
            let bit = NativeToolVisibilityState::bit(inspection.registry, name)
                .ok_or(Error::Denied("Tool is not registered"))?;
            if selected.is_some_and(|selection| !selection.contains(name))
                || self.state.mask() & bit == 0
            {
                return Err(Error::Denied("Tool is outside current declaration"));
            }
            if !inspection.registry.allows_bound(
                inspection.actor,
                inspection.policy,
                name,
                inspection.gate,
            ) {
                return Err(Error::Denied("Tool is not currently callable"));
            }
            if requested & bit != 0 {
                return Err(Error::Conflict("duplicate Tool visibility name"));
            }
            requested |= bit;
        }
        let controlled = inspection
            .registry
            .tools
            .keys()
            .enumerate()
            .filter(|(_, name)| inspection.scope.entries.contains_key(*name))
            .fold(0u32, |mask, (index, _)| mask | (1u32 << index));
        let keep = !controlled | requested;
        self.state
            .mask
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
                (requested & !current == 0).then_some(current & keep)
            })
            .map_err(|_| Error::Denied("cannot restore a hidden Tool"))?;
        Ok(())
    }
}

/// Callback-borrowed metadata over an exact host-selected Tool scope.
/// This cannot register, grant, execute or change model declarations.
#[derive(Clone, Copy)]
pub struct NativeToolInspection<'a> {
    registry: &'a ToolRegistry,
    scope: &'a ToolSelection,
    actor: &'a PrincipalId,
    policy: &'a ToolPolicy,
    declarations: NativeToolDeclarations<'a>,
    gate: Option<&'a dyn crate::control::AgentStepGate>,
}

impl std::fmt::Debug for NativeToolInspection<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeToolInspection")
            .finish_non_exhaustive()
    }
}

impl NativeToolInspection<'_> {
    pub fn actor(&self) -> &PrincipalId {
        self.actor
    }

    /// Original metadata scope, not a snapshot of policy or availability.
    pub fn selection(&self) -> &ToolSelection {
        self.scope
    }

    /// Out-of-scope names never trigger an availability probe.
    pub fn is_callable(&self, name: &str) -> bool {
        self.scope.contains(name)
            && self
                .registry
                .allows_bound(self.actor, self.policy, name, self.gate)
    }

    pub fn is_visible(&self, name: &str) -> bool {
        self.declarations.contains(self.registry, name) && self.is_callable(name)
    }

    /// Cached registered schemas inside this callback's exact disclosure scope.
    pub fn registered(&self) -> Vec<ToolSpec> {
        self.scope.specs()
    }

    /// Scoped registrations allowed by current availability, policy and Envelope.
    /// The returned metadata is an observation, never an invocation grant.
    pub fn callable(&self) -> Vec<ToolSpec> {
        self.inspect(|name| self.is_callable(name))
    }

    /// Currently callable scoped registrations in the original declaration boundary.
    /// Prompt is prospective; Tool callbacks use their originating invocation.
    pub fn visible(&self) -> Vec<ToolSpec> {
        self.inspect(|name| self.is_visible(name))
    }

    fn inspect(&self, include: impl Fn(&str) -> bool) -> Vec<ToolSpec> {
        self.scope
            .entries
            .values()
            .filter(|entry| include(&entry.spec.name))
            .map(|entry| entry.spec.clone())
            .collect()
    }
}

/// Original Agent borrow for its Prompt and Tool callback dispatch.
#[derive(Clone, Copy)]
pub(crate) struct NativeToolInspectionHost<'a> {
    pub registry: &'a ToolRegistry,
    pub authority: &'a ToolBindingAuthority,
    pub actor: &'a PrincipalId,
    pub policy: &'a ToolPolicy,
    pub declarations: NativeToolDeclarations<'a>,
    pub gate: Option<&'a dyn crate::control::AgentStepGate>,
}

impl<'a> NativeToolInspectionHost<'a> {
    pub fn matches_event(self, event: &crate::HookEvent) -> bool {
        matches!(
            (self.declarations, event),
            (
                NativeToolDeclarations::Prompt { .. },
                crate::HookEvent::Prompt { .. }
            ) | (
                NativeToolDeclarations::Invocation(_),
                crate::HookEvent::ToolCall { .. } | crate::HookEvent::ToolResult { .. }
            )
        )
    }

    pub fn is_prompt(self) -> bool {
        matches!(self.declarations, NativeToolDeclarations::Prompt { .. })
    }

    pub fn scoped(self, scope: &'a ToolSelection) -> Result<NativeToolInspection<'a>> {
        scope.validate_for(self.authority, self.registry)?;
        if let NativeToolDeclarations::Prompt {
            selected: Some(selected),
            ..
        } = self.declarations
        {
            selected.validate_for(self.authority, self.registry)?;
        }
        Ok(NativeToolInspection {
            registry: self.registry,
            scope,
            actor: self.actor,
            policy: self.policy,
            declarations: self.declarations,
            gate: self.gate,
        })
    }

    pub fn scoped_visibility(
        self,
        scope: &'a ToolVisibilityScope,
    ) -> Result<NativeToolVisibility<'a>> {
        let NativeToolDeclarations::Prompt {
            visibility: Some(state),
            ..
        } = self.declarations
        else {
            return Err(Error::Denied("native Tool visibility is unavailable"));
        };
        Ok(NativeToolVisibility {
            inspection: self.scoped(&scope.selection)?,
            state,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct BindingKey {
    actor: String,
    name: String,
    source_kind: u8,
    source_id: String,
    source_epoch: u64,
    effect: u8,
    site: String,
}
fn binding_effect_key(effect: &ToolEffect) -> u8 {
    match effect {
        ToolEffect::Read => 0,
        ToolEffect::Write => 1,
        ToolEffect::Process => 2,
        ToolEffect::Control => 3,
        ToolEffect::Unknown => 4,
    }
}
fn binding_source_key(kind: SourceKind) -> u8 {
    match kind {
        SourceKind::Host => 0,
        SourceKind::Mcp => 1,
        SourceKind::Extension => 2,
    }
}
fn binding_key(
    actor: &PrincipalId,
    name: &str,
    source: &ToolSource,
    effect: &ToolEffect,
    site: &str,
) -> BindingKey {
    BindingKey {
        actor: actor.as_str().to_owned(),
        name: name.to_owned(),
        source_kind: binding_source_key(source.kind),
        source_id: source.id.clone(),
        source_epoch: source.epoch,
        effect: binding_effect_key(effect),
        site: site.to_owned(),
    }
}

fn revalidate_binding_view(
    view: &BindingView,
    actor: &PrincipalId,
    binding: &ToolBindingSnapshot,
) -> Result<()> {
    let key = binding_key(
        actor,
        &binding.name,
        &binding.source,
        &binding.effect,
        &binding.execution_site,
    );
    if view.registry.binding_revision(&binding.name) != Some(binding.registry_revision)
        || view.generations.get(&key).copied() != Some(binding.authority_revision)
        || binding.execution_site != view.policy.execution_site
        || view.registry.source_of(&binding.name) != Some(&binding.source)
        || view.registry.effect_of(&binding.name) != Some(&binding.effect)
        || view.registry.claim_route_of(&binding.name) != binding.claim_route
        || !view.registry.allows(actor, &view.policy, &binding.name)
    {
        return Err(Error::Denied("captured tool binding is no longer live"));
    }
    Ok(())
}

fn revalidate_capability_view(
    view: &BindingView,
    actor: &PrincipalId,
    binding: &ToolCapabilitySnapshot,
) -> Result<()> {
    if binding.execution_site != view.policy.execution_site {
        return Err(Error::Denied("captured capability execution site changed"));
    }
    let descriptor = Capability::new(
        &binding.name,
        binding.source.as_kernel()?,
        kernel_effect(&binding.effect),
    )
    .map_err(|_| Error::Denied("invalid exact capability"))?;
    let permitted = view.policy.source_grants.get(actor).is_some_and(|grants| {
        grants
            .iter()
            .any(|grant| grant.permits(actor.as_str(), &view.policy.execution_site, &descriptor))
    });
    if !permitted {
        return Err(Error::Denied("captured capability is no longer granted"));
    }
    let key = binding_key(
        actor,
        &binding.name,
        &binding.source,
        &binding.effect,
        &binding.execution_site,
    );
    if view.generations.get(&key).copied() != Some(binding.authority_revision) {
        return Err(Error::Denied("captured capability generation changed"));
    }
    Ok(())
}

#[derive(Clone, Default)]
struct BindingView {
    registry: ToolRegistry,
    policy: ToolPolicy,
    generations: BTreeMap<BindingKey, u64>,
    next_generation: u64,
    publication_revision: u64,
}

impl BindingView {
    fn permitted_entry(&self, actor: &PrincipalId, name: &str) -> Result<&Arc<RegisteredTool>> {
        self.registry
            .tools
            .get(name)
            .filter(|entry| entry.allowed(actor, &self.policy))
            .ok_or(Error::Denied("tool is not currently permitted"))
    }

    fn snapshot_of(
        &self,
        actor: &PrincipalId,
        entry: &RegisteredTool,
    ) -> Result<ToolBindingSnapshot> {
        let site = &self.policy.execution_site;
        let key = binding_key(
            actor,
            &entry.spec.name,
            &entry.source,
            &entry.spec.effect,
            site,
        );
        Ok(ToolBindingSnapshot {
            name: entry.spec.name.clone(),
            registry_revision: entry.registered_revision,
            authority_revision: *self
                .generations
                .get(&key)
                .ok_or(Error::Denied("tool grant generation unavailable"))?,
            source: entry.source.clone(),
            effect: entry.spec.effect.clone(),
            claim_route: entry.claim_route,
            execution_site: site.clone(),
        })
    }
}

/// Read-only live view of the current tool registry + grants for long-lived
/// host services such as Job execution. It can never register or grant tools.
struct ToolBindingAuthorityInner {
    view: RwLock<BindingView>,
    changes: tokio::sync::watch::Sender<u64>,
}
#[derive(Clone)]
pub struct ToolBindingAuthority {
    inner: Arc<ToolBindingAuthorityInner>,
}

/// Registration-owned adapters must not retain their own registry through
/// an authority cycle. Upgrade only for the lifetime of an invocation.
#[derive(Clone, Debug)]
pub struct WeakToolBindingAuthority {
    inner: Weak<ToolBindingAuthorityInner>,
}

impl WeakToolBindingAuthority {
    pub(crate) fn same_issuer(&self, other: &Self) -> bool {
        self.inner.ptr_eq(&other.inner)
    }

    pub fn belongs_to(&self, authority: &ToolBindingAuthority) -> bool {
        std::ptr::eq(self.inner.as_ptr(), Arc::as_ptr(&authority.inner))
    }

    pub fn upgrade(&self) -> Result<ToolBindingAuthority> {
        self.inner
            .upgrade()
            .map(|inner| ToolBindingAuthority { inner })
            .ok_or(Error::Denied("original tool authority owner is gone"))
    }
}

impl Default for ToolBindingAuthority {
    fn default() -> Self {
        let (changes, _) = tokio::sync::watch::channel(0u64);
        Self {
            inner: Arc::new(ToolBindingAuthorityInner {
                view: RwLock::new(BindingView::default()),
                changes,
            }),
        }
    }
}
impl ToolBindingAuthority {
    /// Host selects one exact native Read leaf, for one admitted child.
    /// Selection alone grants no effect and cannot outlive either registration.
    pub fn authorize_authored_read(
        &self,
        parent: &str,
        target: &str,
    ) -> Result<Arc<AuthoredReadScope>> {
        self.authorize_authored_reads(parent, &[target], 1)
    }

    /// Select exact native Read leaves and an explicit per-callback ceiling.
    /// Calls are sequential; repeat calls to a selected leaf count separately.
    /// This never extends the original Turn capacity, deadline or current grants.
    pub fn authorize_authored_reads(
        &self,
        parent: &str,
        targets: &[&str],
        max_calls: u32,
    ) -> Result<Arc<AuthoredReadScope>> {
        if targets.is_empty() || targets.len() > 32 {
            return Err(Error::Limit(
                "authored Read requires 1 to 32 selected targets",
            ));
        }
        if max_calls == 0 || max_calls > aw_agent_kernel::turn::MAX_CALLS {
            return Err(Error::Limit("invalid authored Read call ceiling"));
        }
        let view = self
            .inner
            .view
            .read()
            .map_err(|_| Error::Denied("tool binding authority poisoned"))?;
        let parent_entry = view
            .registry
            .tools
            .get(parent)
            .ok_or(Error::Denied("authored parent is not registered"))?;
        if !parent_entry.source.is_trusted_host()
            || parent_entry.claim_route.is_some()
            || parent_entry.requires_native_approval
        {
            return Err(Error::Denied(
                "authored Read requires an unreviewed native non-claim parent",
            ));
        }
        let mut selected = Vec::with_capacity(targets.len());
        for (index, &target) in targets.iter().enumerate() {
            if targets[..index].contains(&target) {
                return Err(Error::Conflict("duplicate authored Read target"));
            }
            let entry = view
                .registry
                .tools
                .get(target)
                .ok_or(Error::Denied("authored Read target is not registered"))?;
            if parent == target
                || Arc::ptr_eq(&parent_entry.tool, &entry.tool)
                || !entry.source.is_trusted_host()
                || entry.claim_route.is_some()
                || entry.spec.effect != ToolEffect::Read
            {
                return Err(Error::Denied(
                    "authored Read requires distinct native non-claim registrations",
                ));
            }
            selected.push((target.to_owned(), Arc::downgrade(entry)));
        }
        Ok(Arc::new(AuthoredReadScope {
            authority: self.downgrade(),
            parent: parent.to_owned(),
            parent_registration: Arc::downgrade(parent_entry),
            targets: selected.into_boxed_slice(),
            max_calls,
        }))
    }

    /// Capture a bounded subset of this owner's cached registrations.
    /// Empty is explicit; duplicate or unknown names refuse. This reads no actor
    /// grants and invokes no Tool callbacks, including availability discovery.
    pub fn select_tools(&self, names: &[&str]) -> Result<ToolSelection> {
        self.select_registrations(names, None)
    }

    /// Capture only registered members of a host-defined name set whose cached
    /// source and effect match. Absent or mismatched entries are omitted. This
    /// performs no availability callbacks or grant checks.
    pub fn select_registered_tools(
        &self,
        names: &[&str],
        source: &ToolSource,
        effect: &ToolEffect,
    ) -> Result<ToolSelection> {
        self.select_registrations(names, Some((source, effect)))
    }

    fn select_registrations(
        &self,
        names: &[&str],
        filter: Option<(&ToolSource, &ToolEffect)>,
    ) -> Result<ToolSelection> {
        if names.len() > 32 {
            return Err(Error::Limit("at most 32 selected tools"));
        }
        let view = self.view()?;
        let mut entries = BTreeMap::new();
        for name in names {
            let entry = match (view.registry.tools.get(*name), filter) {
                (Some(entry), None) => entry,
                (Some(entry), Some((source, effect)))
                    if &entry.source == source && &entry.spec.effect == effect =>
                {
                    entry
                }
                (_, Some(_)) => continue,
                (None, None) => return Err(Error::Denied("selected Tool is not registered")),
            };
            if entries.insert((*name).to_owned(), entry.clone()).is_some() {
                return Err(Error::Conflict("duplicate selected Tool"));
            }
        }
        Ok(ToolSelection {
            entries,
            authority: self.downgrade(),
        })
    }

    /// Authorize native Prompt restriction over exact registrations, separately
    /// from inspection. This captures neither ToolPolicy grants nor availability.
    pub fn authorize_tool_visibility(&self, names: &[&str]) -> Result<ToolVisibilityScope> {
        Ok(ToolVisibilityScope {
            selection: self.select_tools(names)?,
        })
    }

    pub fn downgrade(&self) -> WeakToolBindingAuthority {
        WeakToolBindingAuthority {
            inner: Arc::downgrade(&self.inner),
        }
    }

    pub(crate) fn publish(&self, registry: &ToolRegistry, policy: &ToolPolicy) -> Result<()> {
        let mut view = self
            .inner
            .view
            .write()
            .map_err(|_| Error::Denied("tool binding authority poisoned"))?;
        let current = policy
            .source_grants
            .iter()
            .flat_map(|(actor, grants)| {
                grants.iter().map(move |grant| {
                    binding_key(
                        actor,
                        &grant.name,
                        &grant.source,
                        match grant.effect {
                            Effect::Read => &ToolEffect::Read,
                            Effect::Write => &ToolEffect::Write,
                            Effect::Process => &ToolEffect::Process,
                            Effect::Control => &ToolEffect::Control,
                            Effect::Unknown => &ToolEffect::Unknown,
                        },
                        &grant.site,
                    )
                })
            })
            .collect::<BTreeSet<_>>();
        let previous = &view.generations;
        let mut generations = BTreeMap::new();
        let mut next_generation = view.next_generation;
        for key in current {
            // Sibling Agent registries can publish different implementations
            // with the same name and local revision under this shared issuer.
            let registration = |registry: &ToolRegistry| {
                registry
                    .tools
                    .get(&key.name)
                    .filter(|entry| {
                        binding_source_key(entry.source.kind) == key.source_kind
                            && entry.source.id == key.source_id
                            && entry.source.epoch == key.source_epoch
                            && binding_effect_key(&entry.spec.effect) == key.effect
                    })
                    .map(Arc::as_ptr)
            };
            let generation = if let Some(existing) = previous
                .get(&key)
                .filter(|_| registration(&view.registry) == registration(registry))
            {
                *existing
            } else {
                next_generation = next_generation
                    .checked_add(1)
                    .ok_or(Error::Limit("tool authority generations exhausted"))?;
                next_generation
            };
            generations.insert(key, generation);
        }
        let revision = view
            .publication_revision
            .checked_add(1)
            .ok_or(Error::Limit("tool authority publications exhausted"))?;
        view.registry = registry.clone();
        view.policy = policy.clone();
        view.generations = generations;
        view.next_generation = next_generation;
        view.publication_revision = revision;
        drop(view);
        self.inner.changes.send_replace(revision);
        Ok(())
    }

    fn view(&self) -> Result<std::sync::RwLockReadGuard<'_, BindingView>> {
        self.inner
            .view
            .read()
            .map_err(|_| Error::Denied("tool binding authority poisoned"))
    }

    pub fn permitted_bindings(&self, actor: &PrincipalId) -> Result<Vec<ToolBindingSnapshot>> {
        let view = self.view()?;
        view.registry
            .tools
            .values()
            .filter(|entry| entry.allowed(actor, &view.policy))
            .map(|entry| view.snapshot_of(actor, entry))
            .collect()
    }

    pub fn permitted_binding(
        &self,
        actor: &PrincipalId,
        name: &str,
    ) -> Result<ToolBindingSnapshot> {
        let view = self.view()?;
        view.snapshot_of(actor, view.permitted_entry(actor, name)?)
    }

    /// Capture one exact current capability that is intentionally not a
    /// registered model tool (for example live Process stdin or Agent wake
    /// authority). This never advertises or registers a tool and never infers
    /// authority from the capability name.
    pub fn permitted_capability_binding(
        &self,
        actor: &PrincipalId,
        name: &str,
        source: &ToolSource,
        effect: &ToolEffect,
    ) -> Result<ToolCapabilitySnapshot> {
        let view = self
            .inner
            .view
            .read()
            .map_err(|_| Error::Denied("tool binding authority poisoned"))?;
        let descriptor = Capability::new(name, source.as_kernel()?, kernel_effect(effect))
            .map_err(|_| Error::Denied("invalid exact capability"))?;
        let permitted = view.policy.source_grants.get(actor).is_some_and(|grants| {
            grants.iter().any(|grant| {
                grant.permits(actor.as_str(), &view.policy.execution_site, &descriptor)
            })
        });
        if !permitted {
            return Err(Error::Denied("exact capability is not currently granted"));
        }
        let key = binding_key(actor, name, source, effect, &view.policy.execution_site);
        let authority_revision = *view
            .generations
            .get(&key)
            .ok_or(Error::Denied("capability grant generation unavailable"))?;
        Ok(ToolCapabilitySnapshot {
            name: name.to_owned(),
            authority_revision,
            source: source.clone(),
            effect: effect.clone(),
            execution_site: view.policy.execution_site.clone(),
        })
    }

    pub fn permits_capability(
        &self,
        actor: &PrincipalId,
        name: &str,
        source: &ToolSource,
        effect: &ToolEffect,
    ) -> Result<()> {
        self.permitted_capability_binding(actor, name, source, effect)
            .map(|_| ())
    }

    pub fn revalidate_capability(
        &self,
        actor: &PrincipalId,
        binding: &ToolCapabilitySnapshot,
    ) -> Result<()> {
        let view = self
            .inner
            .view
            .read()
            .map_err(|_| Error::Denied("tool binding authority poisoned"))?;
        revalidate_capability_view(&view, actor, binding)
    }

    /// Wait until this exact captured binding is no longer live. Unrelated
    /// publications merely wake and revalidate; they never revoke this binding.
    /// A poisoned/unavailable authority fails closed as not-live.
    pub async fn wait_until_not_live(&self, actor: &PrincipalId, binding: &ToolBindingSnapshot) {
        let mut changes = self.inner.changes.subscribe();
        loop {
            if self.revalidate(actor, binding).is_err() {
                return;
            }
            if changes.changed().await.is_err() {
                return;
            }
        }
    }

    pub fn revalidate(&self, actor: &PrincipalId, binding: &ToolBindingSnapshot) -> Result<()> {
        let view = self
            .inner
            .view
            .read()
            .map_err(|_| Error::Denied("tool binding authority poisoned"))?;
        revalidate_binding_view(&view, actor, binding)
    }

    /// Serialize one durable authorization commit against ToolBinding
    /// publication/revocation. Revocation needs the write guard: if it commits
    /// first this revalidation denies, while a caller holding this read guard
    /// may durably commit exactly one already-authorized attempt before the
    /// revocation publication can proceed.
    pub fn with_revalidated_binding<T>(
        &self,
        actor: &PrincipalId,
        binding: &ToolBindingSnapshot,
        commit: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.with_revalidated_bindings(actor, &[binding], commit)
    }

    /// Check the original constructor and peer node under ONE publication
    /// lock. Never nest read locks around an awaiting/revocable operation.
    pub fn with_revalidated_bindings<T>(
        &self,
        actor: &PrincipalId,
        bindings: &[&ToolBindingSnapshot],
        commit: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.with_revalidated_authority(actor, bindings, &[], commit)
    }

    /// Fence exact Tool and non-model capability grants under the same original
    /// publication guard. The synchronous commit must not await or reenter it.
    pub fn with_revalidated_authority<T>(
        &self,
        actor: &PrincipalId,
        bindings: &[&ToolBindingSnapshot],
        capabilities: &[&ToolCapabilitySnapshot],
        commit: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        if bindings.is_empty() && capabilities.is_empty() {
            return Err(Error::Denied("empty tool authority fence"));
        }
        let view = self
            .inner
            .view
            .read()
            .map_err(|_| Error::Denied("tool binding authority poisoned"))?;
        for binding in bindings {
            revalidate_binding_view(&view, actor, binding)?;
        }
        for capability in capabilities {
            revalidate_capability_view(&view, actor, capability)?;
        }
        commit()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    Running,
    Succeeded,
    Failed,
    Denied,
    Interrupted,
}
/// Same-Turn parent and exact child source. Evidence, not a bearer grant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthoredToolOrigin {
    pub parent_call_id: String,
    pub source: crate::ToolSourceEvidence,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "ToolRecordWire")]
pub struct ToolRecord {
    pub call: ToolCall,
    pub effect: ToolEffect,
    pub execution_site: String,
    pub status: ToolStatus,
    pub output: Option<ToolOutput>,
    pub authored: Option<Box<AuthoredToolOrigin>>,
}

impl ToolEffect {
    /// Bounded native file protocol. Names alone never authorize execution
    /// or disclosure; the owner also verifies the trusted registration.
    pub fn checkpoint_file(name: &str) -> Option<Self> {
        match name {
            "read" | "ls" | "find" | "grep" | "bread" => Some(Self::Read),
            "edit" | "write" | "patch" | "cp" | "mv" | "rm" | "bwrite" | "bedit" => {
                Some(Self::Write)
            }
            _ => None,
        }
    }
}

impl ToolRecord {
    pub(crate) const SUPERSEDED: &'static str =
        "denied before execution (superseded by authenticated same-Turn authority update)";

    /// Compare a public result only in its original journal context. Supersession
    /// requires a separate matching authority boundary and no Tool intent.
    pub fn checkpoint_output(&self, superseded: bool) -> Option<&ToolOutput> {
        let output = self.output.as_ref()?;
        let settled = if superseded {
            self.status == ToolStatus::Denied
                && output.is_error
                && output.content == Self::SUPERSEDED
        } else {
            self.status == ToolStatus::Succeeded && !output.is_error
        };
        (settled
            && self.execution_site == "local"
            && self.authored.is_none()
            && !output.truncated
            && self.effect == ToolEffect::checkpoint_file(&self.call.name)?)
        .then_some(output)
    }

    /// Structural evidence only. The journal proves the original parent.
    pub fn validate_authored_origin(&self) -> Result<()> {
        let Some(origin) = self.authored.as_deref() else {
            return Ok(());
        };
        aw_agent_kernel::turn::AuthoredCall {
            parent_id: &origin.parent_call_id,
            call: aw_agent_kernel::turn::ProposedCall {
                id: &self.call.id,
                name: &self.call.name,
            },
            effect: kernel_effect(&self.effect),
        }
        .validate()
        .map_err(|_| Error::Denied("invalid authored Tool origin"))?;
        if self.status == ToolStatus::Denied || origin.source.claim_route.is_some() {
            return Err(Error::Denied("unsupported authored Tool intent or receipt"));
        }
        origin.source.validate()?;
        self.call.validate_envelope()
    }

    /// JSON node/record readers can detect the explicit version without
    /// decoding or copying its arguments and outputs.
    pub const AUTHORED_CALL_FIELD: &'static str = "authored_call_v1";
}

// Do not add optional origin metadata beside the legacy call: old readers
// would ignore it. A distinct versioned call field is mandatory for a child.
// Ordinary records retain their exact legacy encoding and field order.
#[derive(Serialize)]
struct AuthoredCallRef<'a> {
    call: &'a ToolCall,
    origin: &'a AuthoredToolOrigin,
}

impl Serialize for ToolRecord {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut record = serializer.serialize_struct("ToolRecord", 5)?;
        if let Some(origin) = self.authored.as_deref() {
            record.serialize_field(
                Self::AUTHORED_CALL_FIELD,
                &AuthoredCallRef {
                    call: &self.call,
                    origin,
                },
            )?;
        } else {
            record.serialize_field("call", &self.call)?;
        }
        record.serialize_field("effect", &self.effect)?;
        record.serialize_field("execution_site", &self.execution_site)?;
        record.serialize_field("status", &self.status)?;
        record.serialize_field("output", &self.output)?;
        record.end()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AuthoredCallWire {
    call: ToolCall,
    origin: AuthoredToolOrigin,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolRecordWire {
    #[serde(default)]
    call: Option<ToolCall>,
    #[serde(default)]
    authored_call_v1: Option<AuthoredCallWire>,
    effect: ToolEffect,
    execution_site: String,
    status: ToolStatus,
    output: Option<ToolOutput>,
}

impl TryFrom<ToolRecordWire> for ToolRecord {
    type Error = Error;

    fn try_from(wire: ToolRecordWire) -> Result<Self> {
        let (call, authored) = match (wire.call, wire.authored_call_v1) {
            (Some(call), None) => (call, None),
            (None, Some(child)) => (child.call, Some(Box::new(child.origin))),
            _ => {
                return Err(Error::Protocol(
                    "Tool record needs exactly one call representation",
                ))
            }
        };
        let record = Self {
            call,
            authored,
            effect: wire.effect,
            execution_site: wire.execution_site,
            status: wire.status,
            output: wire.output,
        };
        record.validate_authored_origin()?;
        Ok(record)
    }
}

#[cfg(test)]
mod binding_authority_tests {
    use super::*;

    struct ReadTool(&'static str);
    impl Tool for ReadTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: self.0.into(),
                description: "fixture".into(),
                parameters: serde_json::json!({"type":"object"}),
                effect: ToolEffect::Read,
            }
        }
        fn validate(&self, _: &Value) -> Result<()> {
            Ok(())
        }
        fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
            Box::pin(async { Ok(ToolOutput::text("ok")) })
        }
    }

    struct CeilingTool {
        name: &'static str,
        ceiling: Arc<AtomicUsize>,
    }
    impl Tool for CeilingTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: self.name.into(),
                description: "fixture".into(),
                parameters: serde_json::json!({"type":"object"}),
                effect: ToolEffect::Read,
            }
        }
        fn result_ceiling_bytes(&self) -> usize {
            self.ceiling.load(Ordering::SeqCst)
        }
        fn validate(&self, _: &Value) -> Result<()> {
            Ok(())
        }
        fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
            Box::pin(async { Ok(ToolOutput::text("ok")) })
        }
    }

    #[test]
    fn native_tool_inspection_keeps_scope_grants_and_live_envelope_distinct() {
        struct Gate(AtomicBool);
        impl crate::control::AgentStepGate for Gate {
            fn checkpoint<'a>(
                &'a self,
                _: u64,
                _: u32,
                _: crate::control::AgentGatePoint,
            ) -> crate::journal::JournalFuture<'a, ()> {
                Box::pin(async { Ok(()) })
            }
            fn allow_tool(&self, _: &str, _: &ToolSource, _: &ToolEffect) -> Result<()> {
                if self.0.load(Ordering::SeqCst) {
                    Ok(())
                } else {
                    Err(Error::Denied("revoked fixture Envelope"))
                }
            }
        }
        let actor = PrincipalId::new("actor").unwrap();
        let mut registry = ToolRegistry::default();
        let mut policy = ToolPolicy::default();
        for name in ["a", "b", "c", "hidden"] {
            registry.register(Arc::new(ReadTool(name))).unwrap();
        }
        for name in ["a", "b", "hidden"] {
            policy
                .permit_host(actor.clone(), name, &ToolEffect::Read)
                .unwrap();
        }
        let authority = ToolBindingAuthority::default();
        authority.publish(&registry, &policy).unwrap();
        let scope = authority.select_tools(&["a", "b", "c"]).unwrap();
        let selected = authority.select_tools(&["a"]).unwrap();
        let gate = Gate(AtomicBool::new(true));
        let host = NativeToolInspectionHost {
            registry: &registry,
            authority: &authority,
            actor: &actor,
            policy: &policy,
            declarations: NativeToolDeclarations::Prompt {
                selected: Some(&selected),
                visibility: None,
            },
            gate: Some(&gate),
        };
        let view = host.scoped(&scope).unwrap();
        let names =
            |specs: Vec<ToolSpec>| specs.into_iter().map(|spec| spec.name).collect::<Vec<_>>();
        assert_eq!(names(view.registered()), ["a", "b", "c"]);
        assert_eq!(names(view.callable()), ["a", "b"]);
        assert_eq!(names(view.visible()), ["a"]);
        gate.0.store(false, Ordering::SeqCst);
        assert_eq!(names(view.registered()), ["a", "b", "c"]);
        assert!(view.callable().is_empty());
        assert!(view.visible().is_empty());
        gate.0.store(true, Ordering::SeqCst);
        assert_eq!(names(view.visible()), ["a"]);
        let identity = InvocationIdentity {
            actor: actor.clone(),
            account_id: "account".into(),
            account_owner: crate::AccountOwner::User(actor.clone()),
            payer: crate::BillingOwner::User(actor.clone()),
            credential_custody: crate::CredentialCustody::UserDevice("local".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: "model".into(),
            grant_revision: 1,
        };
        let mut changed_identity = identity.clone();
        changed_identity.actor = PrincipalId::new("ungranted").unwrap();
        let mut context = crate::HookContext {
            tools: Some(view),
            ..crate::HookContext::new(1, &identity)
        };
        context.identity = &changed_identity;
        assert_eq!(names(context.tools.unwrap().callable()), ["a", "b"]);

        let declared = authority
            .select_tools(&["b", "c", "hidden"])
            .unwrap()
            .specs();
        let invocation = NativeToolInspectionHost {
            declarations: NativeToolDeclarations::Invocation(&declared),
            ..host
        };
        let actual = invocation.scoped(&scope).unwrap();
        assert!(host.is_prompt());
        assert!(!invocation.is_prompt());
        assert_eq!(names(actual.registered()), ["a", "b", "c"]);
        assert_eq!(names(actual.callable()), ["a", "b"]);
        assert_eq!(names(actual.visible()), ["b"]);
        gate.0.store(false, Ordering::SeqCst);
        assert!(actual.callable().is_empty());
        assert!(actual.visible().is_empty());
        gate.0.store(true, Ordering::SeqCst);
        assert_eq!(names(actual.visible()), ["b"]);
        let no_declarations = NativeToolInspectionHost {
            declarations: NativeToolDeclarations::Invocation(&[]),
            ..host
        }
        .scoped(&scope)
        .unwrap();
        assert_eq!(names(no_declarations.callable()), ["a", "b"]);
        assert!(no_declarations.visible().is_empty());
        let visibility_scope = authority.authorize_tool_visibility(&["a", "b"]).unwrap();
        assert!(invocation.scoped_visibility(&visibility_scope).is_err());

        let foreign = ToolBindingAuthority::default();
        foreign.publish(&registry, &policy).unwrap();
        let foreign_scope = foreign.select_tools(&["a"]).unwrap();
        assert!(host.scoped(&foreign_scope).is_err());
        let empty = authority.select_tools(&[]).unwrap();
        assert!(host.scoped(&empty).unwrap().registered().is_empty());
        assert!(NativeToolInspectionHost {
            declarations: NativeToolDeclarations::Prompt {
                selected: Some(&foreign_scope),
                visibility: None,
            },
            ..host
        }
        .scoped(&scope)
        .is_err());
    }

    #[test]
    fn native_tool_visibility_restricts_only_scoped_declarations_atomically() {
        struct Gate(AtomicBool);
        impl crate::control::AgentStepGate for Gate {
            fn checkpoint<'a>(
                &'a self,
                _: u64,
                _: u32,
                _: crate::control::AgentGatePoint,
            ) -> crate::journal::JournalFuture<'a, ()> {
                Box::pin(async { Ok(()) })
            }
            fn allow_tool(&self, _: &str, _: &ToolSource, _: &ToolEffect) -> Result<()> {
                if self.0.load(Ordering::SeqCst) {
                    Ok(())
                } else {
                    Err(Error::Denied("revoked fixture Envelope"))
                }
            }
        }
        let actor = PrincipalId::new("actor").unwrap();
        let mut registry = ToolRegistry::default();
        let mut policy = ToolPolicy::default();
        for name in ["a", "b", "c", "hidden", "unselected"] {
            registry.register(Arc::new(ReadTool(name))).unwrap();
        }
        for name in ["a", "b", "hidden", "unselected"] {
            policy
                .permit_host(actor.clone(), name, &ToolEffect::Read)
                .unwrap();
        }
        let authority = ToolBindingAuthority::default();
        authority.publish(&registry, &policy).unwrap();
        let inspection_scope = authority
            .select_tools(&["a", "b", "c", "hidden", "unselected"])
            .unwrap();
        let selected = authority.select_tools(&["a", "b", "c", "hidden"]).unwrap();
        let scope = authority
            .authorize_tool_visibility(&["a", "b", "c", "unselected"])
            .unwrap();
        let gate = Gate(AtomicBool::new(true));
        let state = NativeToolVisibilityState::default();
        let host = NativeToolInspectionHost {
            registry: &registry,
            authority: &authority,
            actor: &actor,
            policy: &policy,
            declarations: NativeToolDeclarations::Prompt {
                selected: Some(&selected),
                visibility: Some(&state),
            },
            gate: Some(&gate),
        };
        let names =
            |specs: Vec<ToolSpec>| specs.into_iter().map(|spec| spec.name).collect::<Vec<_>>();
        let inspection = host.scoped(&inspection_scope).unwrap();
        let port = host.scoped_visibility(&scope).unwrap();
        let original = names(inspection.visible());
        assert_eq!(original, ["a", "b", "hidden"]);
        for invalid in [
            vec!["a", "a"],
            vec!["a", "unknown"],
            vec!["a", "hidden"],
            vec!["a", "c"],
            vec!["a", "unselected"],
            vec!["a"; 33],
        ] {
            assert!(port.restrict_visible(&invalid).is_err());
            assert_eq!(names(inspection.visible()), original);
        }
        gate.0.store(false, Ordering::SeqCst);
        assert!(port.restrict_visible(&["a"]).is_err());
        assert!(inspection.visible().is_empty());
        gate.0.store(true, Ordering::SeqCst);
        assert_eq!(names(inspection.visible()), original);

        let foreign = ToolBindingAuthority::default();
        foreign.publish(&registry, &policy).unwrap();
        let foreign_scope = foreign.authorize_tool_visibility(&["a"]).unwrap();
        assert!(foreign_scope.validate_for(&authority, &registry).is_err());
        assert!(host.scoped_visibility(&foreign_scope).is_err());
        assert!(NativeToolInspectionHost {
            declarations: NativeToolDeclarations::Prompt {
                selected: Some(&selected),
                visibility: None,
            },
            ..host
        }
        .scoped_visibility(&scope)
        .is_err());

        port.restrict_visible(&["a"]).unwrap();
        assert_eq!(names(inspection.visible()), ["a", "hidden"]);
        assert_eq!(
            names(inspection.callable()),
            ["a", "b", "hidden", "unselected"]
        );
        assert_eq!(inspection.registered().len(), 5);
        assert!(registry.allows(&actor, &policy, "b"));
        assert!(port.restrict_visible(&["a", "b"]).is_err());
        let later_scope = authority.authorize_tool_visibility(&["b"]).unwrap();
        assert!(host
            .scoped_visibility(&later_scope)
            .unwrap()
            .restrict_visible(&["b"])
            .is_err());
        assert_eq!(names(inspection.visible()), ["a", "hidden"]);
        port.restrict_visible(&[]).unwrap();
        assert_eq!(names(inspection.visible()), ["hidden"]);

        let fresh = NativeToolVisibilityState::default();
        let fresh_host = NativeToolInspectionHost {
            declarations: NativeToolDeclarations::Prompt {
                selected: Some(&selected),
                visibility: Some(&fresh),
            },
            ..host
        };
        assert_eq!(
            names(fresh_host.scoped(&inspection_scope).unwrap().visible()),
            original
        );
        assert!(registry.allows(&actor, &policy, "b"));
    }

    #[test]
    fn selection_retains_exact_registrations_and_original_owner_without_grants() {
        let one: Arc<dyn Tool> = Arc::new(ReadTool("one"));
        let two: Arc<dyn Tool> = Arc::new(ReadTool("two"));
        let mut registry = ToolRegistry::default();
        registry.register(one.clone()).unwrap();
        registry.register(two.clone()).unwrap();
        let authority = ToolBindingAuthority::default();
        let policy = ToolPolicy::default();
        authority.publish(&registry, &policy).unwrap();
        let selected = authority.select_tools(&["two", "one"]).unwrap();
        assert_eq!(
            selected
                .specs()
                .iter()
                .map(|spec| spec.name.as_str())
                .collect::<Vec<_>>(),
            ["one", "two"]
        );
        assert!(Arc::ptr_eq(
            &selected.entries["one"],
            &registry.tools["one"]
        ));
        assert!(authority.select_tools(&["one", "one"]).is_err());
        assert!(authority.select_tools(&["unknown"]).is_err());
        let empty = authority.select_tools(&[]).unwrap();
        assert!(empty.specs().is_empty());
        selected
            .validate_for(&authority, &registry.clone())
            .unwrap();
        empty.validate_for(&authority, &registry).unwrap();
        let actor = PrincipalId::new("actor").unwrap();
        assert!(authority.permitted_bindings(&actor).unwrap().is_empty());

        let foreign = ToolBindingAuthority::default();
        foreign.publish(&registry, &policy).unwrap();
        assert!(selected.validate_for(&foreign, &registry).is_err());
        assert!(empty.validate_for(&foreign, &registry).is_err());

        // Same names, revisions, schemas and even Tool Arcs cannot alias a new
        // registration. Clones and selections share immutable entries and schemas.
        let mut replacement = ToolRegistry::default();
        replacement.register(one).unwrap();
        replacement.register(two).unwrap();
        assert_eq!(registry.revision(), replacement.revision());
        assert!(selected.validate_for(&authority, &replacement).is_err());
        authority.publish(&replacement, &policy).unwrap();
        assert!(selected.revalidate().is_err());
        assert!(selected.validate_for(&authority, &registry).is_err());
        empty.revalidate().unwrap();
        drop(authority);
        assert!(empty.revalidate().is_err());
        assert!(selected.revalidate().is_err());
        assert_eq!(selected.specs().len(), 2);
    }

    #[test]
    fn approval_cannot_be_a_different_implementation_at_the_same_address() {
        #[repr(transparent)]
        struct Wrapper(Port);
        struct Port {
            name: &'static str,
        }
        impl NativeToolApproval for Port {
            fn approve<'a>(
                &'a self,
                _: &'a crate::InvocationContext,
                _: &'a crate::AgentExecutionBinding,
                _: &'a ToolCall,
                _: &'a ToolBindingSnapshot,
            ) -> crate::JournalFuture<'a, ()> {
                unreachable!()
            }
            fn execute_approved<'a>(
                &'a self,
                _: crate::NativeToolCall<'a>,
                _: &'a Value,
            ) -> ToolFuture<'a> {
                unreachable!()
            }
        }
        impl Tool for Wrapper {
            fn native_approval(&self) -> Option<&dyn NativeToolApproval> {
                Some(&self.0)
            }
            fn spec(&self) -> ToolSpec {
                ToolSpec {
                    effect: ToolEffect::Write,
                    ..ReadTool(self.0.name).spec()
                }
            }
            fn validate(&self, _: &Value) -> Result<()> {
                unreachable!()
            }
            fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
                unreachable!()
            }
        }
        let wrapper = Arc::new(Wrapper(Port { name: "wrapper" }));
        assert!(std::ptr::addr_eq(wrapper.as_ref(), &wrapper.0));
        assert!(matches!(
            ToolRegistry::default().register(wrapper),
            Err(Error::Denied("approval differs from registered Tool"))
        ));
    }

    #[test]
    fn result_ceiling_is_validated_and_captured_at_registration() {
        let ceiling = Arc::new(AtomicUsize::new(MAX_TOOL_RESULT_BYTES));
        let mut registry = ToolRegistry::default();
        registry
            .register(Arc::new(CeilingTool {
                name: "bounded",
                ceiling: ceiling.clone(),
            }))
            .unwrap();
        assert_eq!(
            registry.result_ceiling_of("bounded"),
            Some(MAX_TOOL_RESULT_BYTES)
        );
        ceiling.store(MAX_AGENT_TOOL_RESULT_BYTES, Ordering::SeqCst);
        assert_eq!(
            registry.result_ceiling_of("bounded"),
            Some(MAX_TOOL_RESULT_BYTES),
            "registration snapshots the resource ceiling"
        );

        let mut too_large = ToolRegistry::default();
        assert!(too_large
            .register(Arc::new(CeilingTool {
                name: "too_large",
                ceiling: Arc::new(AtomicUsize::new(MAX_AGENT_TOOL_RESULT_BYTES + 1)),
            }))
            .is_err());
        let mut too_small = ToolRegistry::default();
        assert!(too_small
            .register(Arc::new(CeilingTool {
                name: "too_small",
                ceiling: Arc::new(AtomicUsize::new(MIN_TOOL_RESULT_BYTES - 1)),
            }))
            .is_err());

        let mut external = ToolRegistry::default();
        assert!(external
            .register_from(
                Arc::new(CeilingTool {
                    name: "external",
                    ceiling: Arc::new(AtomicUsize::new(MAX_AGENT_TOOL_RESULT_BYTES)),
                }),
                ToolSource::new(SourceKind::Mcp, "mcp-source", 1).unwrap(),
            )
            .is_err());
    }

    #[test]
    fn unrelated_registration_and_grant_preserve_exact_binding_generation() {
        let actor = PrincipalId::new("a").unwrap();
        let mut registry = ToolRegistry::default();
        registry.register(Arc::new(ReadTool("one"))).unwrap();
        let mut policy = ToolPolicy::default();
        policy
            .permit_host(actor.clone(), "one", &ToolEffect::Read)
            .unwrap();
        let authority = ToolBindingAuthority::default();
        authority.publish(&registry, &policy).unwrap();
        let original = authority.permitted_binding(&actor, "one").unwrap();

        registry.register(Arc::new(ReadTool("two"))).unwrap();
        policy
            .permit_host(actor.clone(), "two", &ToolEffect::Read)
            .unwrap();
        authority.publish(&registry, &policy).unwrap();
        let current = authority.permitted_binding(&actor, "one").unwrap();
        assert_eq!(original, current);
        authority.revalidate(&actor, &original).unwrap();

        let mut replacement = ToolRegistry::default();
        replacement.register(Arc::new(ReadTool("one"))).unwrap();
        authority.publish(&replacement, &policy).unwrap();
        assert!(authority.revalidate(&actor, &original).is_err());
        authority.publish(&registry, &policy).unwrap();
        assert!(authority.revalidate(&actor, &original).is_err());

        let two = authority.permitted_binding(&actor, "two").unwrap();
        authority.inner.view.write().unwrap().publication_revision = u64::MAX;
        assert!(matches!(
            authority.publish(&replacement, &policy),
            Err(Error::Limit("tool authority publications exhausted"))
        ));
        authority.revalidate(&actor, &two).unwrap();
    }

    #[test]
    fn refused_host_grants_do_not_reach_agent_dispatch_or_a_later_publication() {
        struct NoModel;
        impl crate::Provider for NoModel {
            fn invoke<'a>(
                &'a self,
                _: crate::ModelCall<'a>,
                _: &'a mut crate::ModelOutput<'_>,
            ) -> crate::ModelFuture<'a> {
                panic!("tool configuration must not call the provider")
            }
        }
        let mut agent = crate::Agent::builder()
            .model(
                Arc::new(NoModel),
                crate::AgentOptions::new("fixture", "model"),
            )
            .tool(ReadTool("ungranted"))
            .build()
            .unwrap();
        let actor = agent.actor().clone();
        agent
            .register_host_tool(Arc::new(ReadTool("original")))
            .unwrap();
        let authority = agent.tool_binding_authority();
        let original = authority.permitted_binding(&actor, "original").unwrap();
        authority.inner.view.write().unwrap().next_generation = u64::MAX;
        for refused in [
            agent.register_host_tool(Arc::new(ReadTool("candidate"))),
            agent.permit_registered_host_tool(actor.clone(), "ungranted"),
            agent.permit_host_capability(actor.clone(), "input", &ToolEffect::Control),
        ] {
            assert!(matches!(
                refused,
                Err(Error::Limit("tool authority generations exhausted"))
            ));
        }
        assert_eq!(agent.registered_tool_names(), ["original", "ungranted"]);
        assert_eq!(
            agent
                .tool_specs()
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["original"]
        );
        authority.revalidate(&actor, &original).unwrap();
        // Removing the original grant needs no new generation, and must not
        // incidentally publish any rejected addition, including non-model input.
        agent
            .revoke_registered_source_tool(&actor, "original", &ToolSource::trusted_host())
            .unwrap();
        assert!(authority.revalidate(&actor, &original).is_err());
        assert!(agent.tool_specs().is_empty());
    }

    #[tokio::test]
    async fn binding_change_wait_ignores_unrelated_publish_and_finishes_on_exact_revoke() {
        let actor = PrincipalId::new("a").unwrap();
        let mut registry = ToolRegistry::default();
        registry.register(Arc::new(ReadTool("one"))).unwrap();
        registry.register(Arc::new(ReadTool("two"))).unwrap();
        let mut policy = ToolPolicy::default();
        policy
            .permit_host(actor.clone(), "one", &ToolEffect::Read)
            .unwrap();
        let authority = ToolBindingAuthority::default();
        authority.publish(&registry, &policy).unwrap();
        let binding = authority.permitted_binding(&actor, "one").unwrap();
        let waiter = {
            let authority = authority.clone();
            let actor = actor.clone();
            let binding = binding.clone();
            tokio::spawn(async move {
                authority.wait_until_not_live(&actor, &binding).await;
            })
        };
        policy
            .permit_host(actor.clone(), "two", &ToolEffect::Read)
            .unwrap();
        authority.publish(&registry, &policy).unwrap();
        tokio::task::yield_now().await;
        assert!(
            !waiter.is_finished(),
            "unrelated grant must not revoke binding"
        );
        policy.revoke_source(&actor, "one", &ToolSource::trusted_host());
        authority.publish(&registry, &policy).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(1), waiter)
            .await
            .expect("exact revoke must wake binding waiter")
            .unwrap();
    }

    #[test]
    fn durable_commit_guard_serializes_exact_revocation_publication() {
        use std::{sync::mpsc, thread, time::Duration};

        let actor = PrincipalId::new("a").unwrap();
        let mut registry = ToolRegistry::default();
        registry.register(Arc::new(ReadTool("one"))).unwrap();
        let mut policy = ToolPolicy::default();
        policy
            .permit_host(actor.clone(), "one", &ToolEffect::Read)
            .unwrap();
        let authority = ToolBindingAuthority::default();
        authority.publish(&registry, &policy).unwrap();
        let binding = authority.permitted_binding(&actor, "one").unwrap();

        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let guarded = {
            let authority = authority.clone();
            let actor = actor.clone();
            let binding = binding.clone();
            thread::spawn(move || {
                authority
                    .with_revalidated_binding(&actor, &binding, || {
                        entered_tx.send(()).unwrap();
                        release_rx.recv().unwrap();
                        Ok(())
                    })
                    .unwrap();
            })
        };
        entered_rx.recv().unwrap();

        policy.revoke_source(&actor, "one", &ToolSource::trusted_host());
        let (published_tx, published_rx) = mpsc::channel();
        let publisher = {
            let authority = authority.clone();
            thread::spawn(move || {
                authority.publish(&registry, &policy).unwrap();
                published_tx.send(()).unwrap();
            })
        };
        assert!(
            published_rx
                .recv_timeout(Duration::from_millis(50))
                .is_err(),
            "revocation publication crossed a live durable-commit read guard"
        );

        release_tx.send(()).unwrap();
        guarded.join().unwrap();
        published_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        publisher.join().unwrap();
        assert!(authority.revalidate(&actor, &binding).is_err());
    }

    #[test]
    fn revoke_then_regrant_mints_new_exact_grant_generation() {
        let actor = PrincipalId::new("a").unwrap();
        let mut registry = ToolRegistry::default();
        registry.register(Arc::new(ReadTool("one"))).unwrap();
        let mut policy = ToolPolicy::default();
        policy
            .permit_host(actor.clone(), "one", &ToolEffect::Read)
            .unwrap();
        let authority = ToolBindingAuthority::default();
        authority.publish(&registry, &policy).unwrap();
        let original = authority.permitted_binding(&actor, "one").unwrap();

        policy.revoke_source(&actor, "one", &ToolSource::trusted_host());
        authority.publish(&registry, &policy).unwrap();
        assert!(authority.revalidate(&actor, &original).is_err());
        policy
            .permit_host(actor.clone(), "one", &ToolEffect::Read)
            .unwrap();
        authority.publish(&registry, &policy).unwrap();
        let current = authority.permitted_binding(&actor, "one").unwrap();
        assert_eq!(current.registry_revision, original.registry_revision);
        assert!(current.authority_revision > original.authority_revision);
        assert!(authority.revalidate(&actor, &original).is_err());
        authority.revalidate(&actor, &current).unwrap();
    }

    struct SpecTool(ToolSpec);
    impl Tool for SpecTool {
        fn spec(&self) -> ToolSpec {
            self.0.clone()
        }
        fn validate(&self, _: &Value) -> Result<()> {
            Ok(())
        }
        fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
            Box::pin(async { Ok(ToolOutput::text("unused")) })
        }
    }

    #[test]
    fn schema_and_argument_limits_count_compact_json_bytes() {
        let register = |parameters| {
            let mut spec = ReadTool("bounded").spec();
            spec.parameters = parameters;
            ToolRegistry::default().register(Arc::new(SpecTool(spec)))
        };
        let quotes = (64 * 1024 - r#"{"x":""}"#.len()) / 2;
        let payload = "\"".repeat(quotes);
        let mut call = ToolCall {
            id: "call".into(),
            name: "bounded".into(),
            arguments: serde_json::json!({"x": payload}),
        };
        assert_eq!(call.validated_argument_bytes().unwrap(), 64 * 1024);
        register(call.arguments).unwrap();

        call.arguments = serde_json::json!({"x": format!("{payload}x")});
        assert!(matches!(call.validate_envelope(), Err(Error::Limit(_))));
        assert!(matches!(
            register(call.arguments),
            Err(Error::Limit("tool schema too large"))
        ));
    }

    fn input_authority_fixture() -> (PrincipalId, ToolRegistry, ToolPolicy, ToolBindingAuthority) {
        let actor = PrincipalId::new("input-actor").unwrap();
        let mut registry = ToolRegistry::default();
        let mut spec = ReadTool("jobs_send").spec();
        spec.effect = ToolEffect::Control;
        registry.register(Arc::new(SpecTool(spec))).unwrap();
        let mut policy = ToolPolicy::default();
        for name in ["jobs_send", "process.input"] {
            policy
                .permit_host(actor.clone(), name, &ToolEffect::Control)
                .unwrap();
        }
        let authority = ToolBindingAuthority::default();
        authority.publish(&registry, &policy).unwrap();
        (actor, registry, policy, authority)
    }

    #[test]
    fn mixed_authority_fence_rejects_regranted_tool_or_capability_before_commit() {
        for changed in ["jobs_send", "process.input"] {
            let (actor, registry, mut policy, authority) = input_authority_fixture();
            let binding = authority.permitted_binding(&actor, "jobs_send").unwrap();
            let capability = authority
                .permitted_capability_binding(
                    &actor,
                    "process.input",
                    &ToolSource::trusted_host(),
                    &ToolEffect::Control,
                )
                .unwrap();
            let entered = AtomicUsize::new(0);
            let commit = || {
                entered.fetch_add(1, Ordering::SeqCst);
                Ok(())
            };
            authority
                .with_revalidated_authority(&actor, &[&binding], &[&capability], commit)
                .unwrap();
            assert_eq!(entered.load(Ordering::SeqCst), 1);

            policy.revoke_source(&actor, changed, &ToolSource::trusted_host());
            authority.publish(&registry, &policy).unwrap();
            assert!(authority
                .with_revalidated_authority(&actor, &[&binding], &[&capability], commit)
                .is_err());
            policy
                .permit_host(actor.clone(), changed, &ToolEffect::Control)
                .unwrap();
            authority.publish(&registry, &policy).unwrap();
            assert!(authority
                .with_revalidated_authority(&actor, &[&binding], &[&capability], commit)
                .is_err());
            assert_eq!(
                entered.load(Ordering::SeqCst),
                1,
                "replacement grant must not revive an original mixed commit"
            );
            if changed == "jobs_send" {
                authority
                    .revalidate_capability(&actor, &capability)
                    .unwrap();
            } else {
                authority.revalidate(&actor, &binding).unwrap();
            }

            let current_binding = authority.permitted_binding(&actor, "jobs_send").unwrap();
            let current_capability = authority
                .permitted_capability_binding(
                    &actor,
                    "process.input",
                    &ToolSource::trusted_host(),
                    &ToolEffect::Control,
                )
                .unwrap();
            authority
                .with_revalidated_authority(
                    &actor,
                    &[&current_binding],
                    &[&current_capability],
                    commit,
                )
                .unwrap();
            assert_eq!(entered.load(Ordering::SeqCst), 2);
            assert!(authority
                .with_revalidated_authority(&actor, &[], &[], commit)
                .is_err());
            assert_eq!(entered.load(Ordering::SeqCst), 2);
        }
    }

    #[test]
    fn mixed_authority_fence_serializes_capability_revocation_publication() {
        use std::{sync::mpsc, thread, time::Duration};

        let (actor, registry, mut policy, authority) = input_authority_fixture();
        let binding = authority.permitted_binding(&actor, "jobs_send").unwrap();
        let capability = authority
            .permitted_capability_binding(
                &actor,
                "process.input",
                &ToolSource::trusted_host(),
                &ToolEffect::Control,
            )
            .unwrap();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let guarded = {
            let authority = authority.clone();
            let actor = actor.clone();
            let binding = binding.clone();
            let capability = capability.clone();
            thread::spawn(move || {
                authority
                    .with_revalidated_authority(&actor, &[&binding], &[&capability], || {
                        entered_tx.send(()).unwrap();
                        release_rx.recv().unwrap();
                        Ok(())
                    })
                    .unwrap()
            })
        };
        entered_rx.recv().unwrap();
        policy.revoke_source(&actor, "process.input", &ToolSource::trusted_host());
        let (published_tx, published_rx) = mpsc::channel();
        let publisher = {
            let authority = authority.clone();
            thread::spawn(move || {
                authority.publish(&registry, &policy).unwrap();
                published_tx.send(()).unwrap();
            })
        };
        let blocked = published_rx
            .recv_timeout(Duration::from_millis(50))
            .is_err();
        release_tx.send(()).unwrap();
        guarded.join().unwrap();
        publisher.join().unwrap();
        assert!(
            blocked,
            "capability publication crossed the original mixed authority commit"
        );
        authority.revalidate(&actor, &binding).unwrap();
        assert!(authority
            .with_revalidated_authority(&actor, &[&binding], &[&capability], || -> Result<()> {
                panic!("revoked input capability must refuse before commit")
            })
            .is_err());
    }

    #[test]
    fn hidden_process_input_capability_is_current_but_never_provider_visible() {
        let actor = PrincipalId::new("a").unwrap();
        let registry = ToolRegistry::default();
        let mut policy = ToolPolicy::default();
        policy
            .permit_host(actor.clone(), "process.input", &ToolEffect::Control)
            .unwrap();
        let authority = ToolBindingAuthority::default();
        authority.publish(&registry, &policy).unwrap();

        assert!(registry.visible(&actor, &policy).is_empty());
        authority
            .permits_capability(
                &actor,
                "process.input",
                &ToolSource::trusted_host(),
                &ToolEffect::Control,
            )
            .unwrap();

        policy.revoke_source(&actor, "process.input", &ToolSource::trusted_host());
        authority.publish(&registry, &policy).unwrap();
        assert!(authority
            .permits_capability(
                &actor,
                "process.input",
                &ToolSource::trusted_host(),
                &ToolEffect::Control,
            )
            .is_err());
    }
}

#[cfg(test)]
mod execution_ownership_tests {
    use super::*;

    #[tokio::test]
    async fn ownership_scope_waits_for_every_lease_and_shares_cancellation() {
        let cancellation = CancellationToken::new();
        let scope = ExecutionOwnershipScope::from_trusted_host(
            "/d:0/i:0/p:0/a:0/t:1/j:g/n:1",
            cancellation.clone(),
        )
        .unwrap();
        let first = scope.acquire().unwrap();
        let second = scope.acquire().unwrap();
        assert_eq!(scope.active(), 2);

        let waiter = {
            let scope = scope.clone();
            tokio::spawn(async move {
                scope.wait_quiescent().await;
            })
        };
        tokio::task::yield_now().await;
        assert!(!waiter.is_finished());

        drop(first);
        tokio::task::yield_now().await;
        assert_eq!(scope.active(), 1);
        assert!(!waiter.is_finished());

        scope.cancellation().cancel();
        cancellation.cancelled().await;
        assert!(cancellation.is_cancelled());

        drop(second);
        waiter.await.unwrap();
        assert_eq!(scope.active(), 0);
        scope.mark_unresolved();
        assert!(scope.is_unresolved());
    }

    #[test]
    fn ownership_scope_identity_is_instance_exact() {
        let one = ExecutionOwnershipScope::from_trusted_host(
            "/d:0/i:0/p:0/a:0/t:1/j:g/n:1",
            CancellationToken::new(),
        )
        .unwrap();
        let clone = one.clone();
        let other = ExecutionOwnershipScope::from_trusted_host(
            "/d:0/i:0/p:0/a:0/t:1/j:g/n:1",
            CancellationToken::new(),
        )
        .unwrap();
        assert!(one.same_instance(&clone));
        assert!(!one.same_instance(&other));
    }
}

#[cfg(test)]
mod parallel_hint_tests {
    use super::*;
    struct PanickingHostTool;
    impl Tool for PanickingHostTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "panic_sched".into(),
                description: "host fixture".into(),
                parameters: serde_json::json!({"type":"object"}),
                effect: ToolEffect::Process,
            }
        }
        fn validate(&self, _: &Value) -> Result<()> {
            Ok(())
        }
        fn can_run_parallel(&self, _: &Value, _: &Value) -> bool {
            panic!("untrusted scheduling hook panic");
        }
        fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
            Box::pin(async { Ok(ToolOutput::text("unused")) })
        }
    }
    #[test]
    fn panicking_scheduling_hint_is_serial_barrier() {
        let value = serde_json::json!({"parallel":true,"writes":[]});
        assert!(!guarded_parallel_hint(&PanickingHostTool, &value, &value));
    }
}

#[cfg(test)]
mod control_effect_tests {
    use super::*;
    use aw_agent_kernel::{
        capability::{Effect, SourceKind},
        envelope::{Access, Budget, Envelope, EnvelopeSpec, ExactGrant, Network},
    };

    #[test]
    fn filesystem_readonly_is_orthogonal_to_exact_control_grant() {
        let source = ToolSource::trusted_host();
        let envelope = Envelope::new(EnvelopeSpec {
            actor: "actor".into(),
            site: "local".into(),
            revision: 1,
            access: Access::ReadOnly,
            network: Network::Deny,
            process: false,
            tty: false,
            microphone: false,
            speaker: false,
            budget: Budget {
                max_model_rounds: 1,
                max_tool_calls: 1,
                max_children: 0,
                max_depth: 0,
                max_output_bytes: 1024,
            },
            grants: vec![ExactGrant {
                name: "jobs_cancel".into(),
                kind: SourceKind::Host,
                source: source.id.clone(),
                source_epoch: source.epoch,
                effect: Effect::Control,
            }],
        })
        .unwrap();
        assert!(envelope_permits_tool(
            &envelope,
            "jobs_cancel",
            &source,
            &ToolEffect::Control
        ));
        assert!(!envelope_permits_tool(
            &envelope,
            "jobs_cancel",
            &source,
            &ToolEffect::Write
        ));
        assert!(!envelope_permits_tool(
            &envelope,
            "other",
            &source,
            &ToolEffect::Control
        ));
    }
}
