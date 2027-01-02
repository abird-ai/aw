//! The UI-independent aw agent SDK. No HTTP client, terminal, web server,
//! subprocess, account discovery or durable store is initialized here.
//!
//! Use [`Agent::builder`] to provide a model transport and optional trusted Rust
//! [`Hook`] callbacks. Both shipped frontends call this same SDK.
//! APIs are pre-1.0 and versioned with the workspace. Nothing is a stable Rust ABI.
pub mod accounts;
pub mod agent;
pub mod auxiliary;
pub mod budget;
pub mod cancellation;
pub mod compaction;
pub mod completion;
pub mod context_program;
pub mod context_registry;
/// Host-only control adapter over one Agent; no independent executor.
pub mod control;
#[cfg(feature = "realtime")]
pub use control::realtime;
pub use control::watcher;
pub use control::{
    ApprovalDecision, Session, SessionAccess, SessionApprovals, SessionInputs, SessionJournal,
    TurnDrive,
};
pub use journal::exchange::Checkpoint;
pub mod conversation;
pub mod error;
pub mod event_handler;
pub mod event_type;
pub mod extension;
pub mod extension_registry;
mod generation;
pub use generation::response;
pub mod harness;
pub mod hook_registry;
/// One typed nonblocking Next/Defer hook service; no alternate Agent engine.
pub mod hooks;
pub use hooks::Hooks;
mod input;
pub mod input_history;
pub use input::{Input, InputPart, Intent, Transcript};
pub mod instructions;
pub mod journal;
pub mod json;
pub mod limits;
pub mod loop_strategy_registry;
mod messages;
#[cfg(feature = "structured-output")]
mod output_schema;
#[cfg(feature = "structured-output")]
pub use output_schema::{OutputSchema, StructuredAnswer, TypedSchema};
pub mod provider;
/// Hosted immutable publication with explicitly owned concurrent readers.
pub mod publication;
mod registry;
pub mod resident;
pub mod retry;
#[cfg(feature = "routing")]
pub mod routing;
/// Session-bound orchestration service; the original Agent and journal stay authoritative.
pub mod runtime;
pub mod sandbox_driver;
pub mod source_driver;
pub mod state_registry;
pub mod tool;
pub mod vault_provider;
pub mod view;

pub use accounts::{
    AccountDescriptor, AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity,
    PrincipalId, ProviderAccounts, ProviderComponent, ProviderSelection, SelectionReader,
};
pub use agent::{
    AcceptedInput, Agent, AgentBuilder, AgentEvent, AgentExecutionBinding, AgentOptions,
    AgentSetup, Agents, BackgroundInput, Delegation, DelegationProgress, DelegationStage, Proposal,
    Round, RoundPolicy, Specialist, Submission, SubmissionRef,
};
pub use agent::{
    NativeAgentState, NativeReadPort, NativeStateOwner, NativeStateWriter, NativeToolCall,
    PreparedNativeRead,
};
pub use auxiliary::{
    AuxiliaryExecutor, AuxiliaryHookStages, AuxiliaryInput, AuxiliaryJournal, AuxiliaryKind,
    AuxiliaryPrompt, AuxiliaryResult, LiveAuxiliaryContext, MAX_AUXILIARY_OUTPUT,
};
pub use aw_agent_kernel::capability::{Effect as CapabilityEffect, SourceKind};
pub use aw_agent_kernel::hook_contract::{HookFlow, Stage as HookStage};
pub use aw_resources::{DeviceLimits, ResourceDomain, Resources, Usage as ResourceUsage};
#[cfg(feature = "prompt-image")]
pub use aw_tools::media::{PromptImage, PromptMedia};
pub use cancellation::CancellationToken;
pub use compaction::{
    CompactionPlan, CompactionPolicy, Decision as CompactionDecision, Mode as CompactionMode,
};
pub use completion::{CompletionMeta, Usage};
pub use context_program::{
    ContextFuture, ContextInput, ContextPrefix, ContextProgram, ContextProjection,
};
pub use context_registry::{
    ContextProgramDescriptor, ContextProgramKey, ContextProgramRegistry,
    ContextProgramRegistryReader,
};
pub use conversation::{
    usage_for, Conversation, InvocationRecord, Message, Outcome, Role, Turn as TurnRecord,
    UsageSummary,
};
pub use error::{Error, Result};
pub use event_handler::{
    EventHandlerDescriptor, EventHandlerKey, EventHandlerRegistry, EventHandlerRegistryReader,
};
pub use event_type::{
    EventKey, EventPayload, EventSchemaRef, EventTypeDescriptor, EventTypeRegistry,
    EventTypeRegistryReader,
};
pub use extension::{DecisionKind, DecisionPhase, Hook, HookContext, HookEvent, HookFuture};
pub use extension_registry::{
    Extension, ExtensionRegistration, ExtensionRegistry, ExtensionRegistrySnapshot, ExtensionUpdate,
};
pub use generation::{Answer, ContentType, Generate, ModelOutput, OutputSpec, Part, Turn};
#[cfg(feature = "prompt-image")]
pub use generation::{IndexedOutput, MediaRef};
pub use harness::{FrozenHarnessInstallation, HarnessExecutionPin, HarnessExecutionScope};
pub use hook_registry::{HookDescriptor, HookKey, HookRegistry, HookRegistryReader};
pub use instructions::{
    InstructionFuture, InstructionHook, InstructionInput, InstructionProgram, InstructionProjection,
};
pub use journal::{
    AdmittedInputSource, AuthorityBoundaryKind, AuthoritySegment, AuthoritySegmentEvidence,
    ContextCheck, ContextRead, HistoryState, InvocationPlan, InvocationStart, JournalAppend,
    JournalEntry, JournalFuture, ModelInvocationAdmission, RequestJournal, ToolSourceEvidence,
    TurnAdmission, TurnJournal, TurnSettlement, TurnStart,
};
pub use loop_strategy_registry::{
    LoopStrategy, LoopStrategyDescriptor, LoopStrategyKey, LoopStrategyRegistry,
    LoopStrategyRegistryReader,
};
#[cfg(feature = "prompt-image")]
pub use provider::PromptPart;
pub use provider::{
    CallBatch, DelegatedBinding, Finish, GenerationSettings, InputDescriptor, InvocationContext,
    InvocationScope, InvocationScopeLifecycle, ModelCall, ModelFuture, ModelIntent, ModelReply,
    ModelRequest, RequestSupport, RetryKind,
};
pub use provider::{DeltaSink, Provider, TurnOptions};
pub use registry::{ComponentVersion, DriverRegistration, DriverVersion, SchemaRegistration};
pub use retry::{
    RetryPolicy as PreDispatchRetryPolicy, MAX_PRE_DISPATCH_RETRIES, MAX_PROVIDER_ATTEMPTS_PER_TURN,
};
#[cfg(feature = "routing")]
pub use routing::{RoutingExecutor, RoutingInput, RoutingJournal, RoutingResult};
pub use sandbox_driver::{
    SandboxDriverDescriptor, SandboxDriverHandle, SandboxDriverRegistry,
    SandboxDriverRegistryReader,
};
pub use source_driver::{
    validate_source_set_hard_limit, CheckpointPolicy, DriverArtifact, DriverKey, DriverNamespace,
    DriverSchemaPin, DriverSchemaPinRef, ExternalEvidence, NamedPreparedSource, NamedSourceAccess,
    PreparedSourceOperation, PreparedSourceSet, RecoveryDescriptor, RecoveryField,
    RecoveryFieldKind, RecoveryInspection, RetainedSourceArtifact, SchemaSupport, SourceAccess,
    SourceAnchor, SourceBinding, SourceBindingSelection, SourceCoverage, SourceDriverCompatibility,
    SourceDriverDescriptor, SourceDriverHandle, SourceDriverRegistry, SourceDriverRegistryReader,
    SourceDriverSchemas, SourceDriverUpgrade, SourceDriverValidation, SourceIdentityField,
    SourceIdentityFieldKind, SourceName, SourceOperationKind, SourcePublicationFence,
    SourcePublicationProof, SourceRecoveryInput, SourceSet, SourceSetLimit,
    DEFAULT_MAX_SOURCES_PER_SANDBOX, HARD_MAX_SOURCES_PER_SANDBOX, MAX_SOURCE_ANCHOR_FIELDS_BYTES,
};
pub use state_registry::{
    NativeStateKey, RegisteredState, StateContract, StateDescriptor, StateKey, StateRegistry,
    StateRegistryReader, StateScope,
};
pub use tool::{
    ApprovalRequest, AuthoredReadRequest, AuthoredReadScope, ExecutionOwnershipLease,
    ExecutionOwnershipScope, NativeToolApproval, NativeToolInspection, NativeToolVisibility, Tool,
    ToolCall, ToolContext, ToolDeclarationEvidence, ToolEffect, ToolFuture, ToolOutput,
    ToolParallelism, ToolPolicy, ToolPolicyLifecycle, ToolRecord, ToolRegistry, ToolRevisionPolicy,
    ToolSelection, ToolSource, ToolSpec, ToolStatus, ToolVisibilityScope,
};
pub use view::{
    AsyncView, View, ViewDescriptor, ViewFailure, ViewHandle, ViewOutcome, ViewRegistry,
    ViewRegistryReader,
};

pub use vault_provider::{
    VaultEntryRef, VaultProjection, VaultProviderDescriptor, VaultProviderHandle,
    VaultProviderRegistry, VaultProviderRegistryReader,
};

pub use messages::{validate_messages, OrderedMessages};

pub mod context;
pub use context::{
    summary_message_digest, valid_digest, validate_evidence_ref, ContextBlock, ContextBlockKind,
    EvidenceRef, InvocationPurpose, PendingContextCapture, PreparedContextBlocks, SummaryExecutor,
    SummaryInput, SummaryJournal, SummaryResult, MAX_CONTEXT_BLOCKS, MAX_SUMMARY_INPUT,
    MAX_SUMMARY_OUTPUT,
};
