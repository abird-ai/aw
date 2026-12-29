#![allow(clippy::type_complexity, clippy::too_many_arguments)]
// SQL row tuples and explicit durable/protocol API signatures intentionally mirror
// reviewed storage/wire contracts. Keep Clippy strict for all other lint classes.

//! SQLite is an optional host crate, never a dependency of aw-agent-core.
//! Owner/service mode remains the default exclusive local owner. Phase 35 also
//! supports an explicit trusted-local shared-lock direct mode whose processes
//! are generation/heartbeat/lease fenced. Immutable nodes store history, branch
//! refs select a path, durable start receipts precede effects.
mod actor_admission;
mod actor_authority_steer;
mod actor_control;
mod actor_custody;
mod actor_notice;
mod actor_peer;
mod actor_queue;
mod agent_extension_state;
mod agent_host;
mod agent_input_plan;
mod agent_job_events;
mod agent_owner;
mod archive;
mod auth_session;
mod authority;
mod authority_replica;
mod auxiliary;
mod chat_budget;
pub use chat_budget::ChatBudgetBlock;
mod checkpoint_owner;
#[cfg(target_os = "linux")]
mod cold_activation_consent;
#[cfg(target_os = "linux")]
mod cold_activation_dry_run;
#[cfg(target_os = "linux")]
mod cold_effect_reconciliation;
#[cfg(target_os = "linux")]
mod cold_quarantine_review;
#[cfg(unix)]
mod composite_staging;
mod construction_receipt;
pub mod context;
mod coordination;
pub mod durability;
mod event_authority;
mod event_causal;
mod event_cutover;
mod event_handler;
mod event_input;
mod event_placement;
mod event_projection;
mod event_publish;
mod event_read;
mod event_retention;
mod event_scan;
mod event_source;
mod event_subscription;
mod extension_secret;
mod harness;
mod harness_binding;
mod history_owner;
mod host_operation;
mod identity_continuity;
#[cfg(any(feature = "prompt-image", feature = "structured-output"))]
mod input_media;
mod job_exposure;
mod journal;
mod model_agent_pause;
mod model_process;
#[cfg(feature = "multiplayer")]
mod multiplayer;
mod oauth_connector;
mod observation;
mod oidc_login;
#[cfg(feature = "pipelines")]
mod pipelines;
mod policy_admission;
mod principal_groups;
mod provider_credentials;
mod queue_execution;
mod remote_start;
mod remote_view;
mod resources;
#[cfg(feature = "routing")]
mod routing;
mod sandbox_owner;
#[cfg(feature = "pipelines")]
mod schedules;
mod secret_custody_inventory;
mod secret_store;
mod session_participation;
mod source_barrier;
mod source_compatibility;
mod source_metadata;
mod store_scope;
mod subagents;
mod turn_observation;
mod types;
mod vault_grants;
mod vault_signing;
mod workflow_history;
mod workspace_replica;
mod workspace_writer;
pub use actor_admission::{
    ActorInputAdmission, ActorInputFact, InputAdmissionState, ParticipantInputAdmission,
    WebInputBinding,
};
pub use actor_authority_steer::{
    AuthoritySteerFact, AuthoritySteerRequest, AuthoritySteerState, ClaimedAuthoritySteer,
};
pub use actor_control::{
    ActorControlAction, ActorControlAdmission, ActorControlFact, ActorControlState,
};
pub use actor_custody::CustodySweep;
pub use actor_notice::{ActorNoticeFact, ActorNoticeRequest, ActorNoticeState, ActorNoticeView};
pub use actor_peer::{ActorPeerGrant, ActorPeerGrantState, ActorPeerPermission};
pub use actor_queue::{
    job_event_queue_id, model_queue_disposition_id, model_queue_request_id,
    queued_input_request_id, ActorQueueFact, ActorQueueRequest, ActorQueueView, AgentSendAdmission,
    ClaimedQueueInput, InputActivity, InputDelivery, InputExecution, QueueAdmission, QueueClaim,
    QueueDriverInput, QueueState, QueueTarget,
};
pub use agent_extension_state::{AgentExtensionState, StateSnapshot};
pub use agent_host::{
    AgentAccessInspection, AgentAdmission, AgentAudienceSummary, AgentCloseAdmission,
    AgentCreateAccess, AgentCreateAccessGrant, AgentCreateContext, AgentCreateRequest,
    AgentInspection, AgentLifecycle, AgentSandboxSelection, AgentSnapshot, AgentStateChange,
    AgentStateOrigin, LocalAgentStartup,
};
pub use agent_input_plan::{
    AgentInputAdd, AgentInputEdit, AgentInputIntent, AgentInputMutationOperation,
    AgentInputMutationReceipt, AgentInputMutationState, AgentInputPlanItem, AgentInputPlanSnapshot,
    AgentInputPlanSummary, AgentInputPlanView, AgentInputSendControl, AgentInputSendStart,
    AgentInputSummary, AgentInputTarget, AgentInputText, HostAgentInputSendStart,
    InputOwnerBinding, PreparedAgentInputSend,
};
pub use agent_job_events::AgentJobWakeAdmission;
pub use agent_owner::{
    AgentAccessEntry, AgentAccessEvidence, AgentAccessSnapshot, AgentPermission, AgentPermissions,
};
pub use auth_session::*;
pub use authority::{
    domain_authority_vote_transcript, DomainAuthorityElectionInfo, DomainAuthorityGrantBundle,
    DomainAuthorityPeerGrantInfo, DomainAuthorityPeerVoteInfo, DomainAuthoritySetInfo,
    DomainAuthorityVoteInfo,
};
pub use authority_replica::{
    domain_authority_snapshot_transcript, DomainAuthorityControlSnapshot,
    DomainAuthorityPromotionInfo, DomainAuthorityReplicaElectionInfo,
    DomainAuthorityReplicaMembership, DomainAuthorityReplicaSnapshotInfo,
    DomainAuthorityReplicaUser,
};
pub use auxiliary::{AuxiliaryHarnessAdmission, AuxiliaryJournalHandle};
use aw_agent_core::{
    Conversation, Error, HistoryState, InvocationContext, InvocationIdentity, JournalFuture,
    Outcome, PrincipalId, Result, Role, SourceDriverRegistry, SourceSetLimit,
};
pub use aw_control::sources::{SourceCondition, SourceJobRegistration};
pub use checkpoint_owner::{
    CheckpointCaptureRequest, CheckpointCaptureSelection, CheckpointCreateScope,
    CheckpointDeleteOutcome, CheckpointLifecycle, CheckpointRestoreLayout,
    CheckpointRestoreRequest, CheckpointRestoreResult, CheckpointRetention, CheckpointSnapshot,
    CheckpointSourceSummary, EmptyBaselineScope, InspectedCheckpointCapture,
    InspectedCheckpointRestore, PreparedCheckpointCapture, PreparedCheckpointRestore,
};
#[cfg(target_os = "linux")]
pub use cold_effect_reconciliation::review::{inspect_quarantined_restore, ColdRestoreReview};
#[cfg(target_os = "linux")]
pub use cold_quarantine_review::ColdQuarantineInspection;
pub use context::{
    ApplyContext, ApplyMode, ContextApplied, ContextJournal, ContextNode, ContextPlan,
    MaterializedContextProjection, MaterializedContextRequest, PlanKind, PrepareContext, Selection,
    SourceSelection, SummaryArtifact, SummaryHarnessAdmission, SummaryOperation, TargetHead,
};
use coordination::queue_store_contention;
pub use coordination::{
    LocalCoordinationLease, LocalLeaseKind, LocalMaintenanceLease, LocalProcessInfo,
};
pub use durability::{
    CommitEvent, CommitEventPage, DurableOperation, PendingRetry, RecoveryHint, RetryClaim,
    RetryMode, RetryPolicy, SemanticMaterializationPolicy, SemanticMaterializationPolicyResult,
    SemanticMaterializeResult, SemanticMaterializedFact, SemanticSyncApply, SemanticSyncBatch,
};
pub use event_handler::{
    EventHandlerAck, EventHandlerActivation, EventHandlerAuthority, EventHandlerDelivery,
    EventHandlerExecutor, EventHandlerPoll, EventHandlerStart, EventHandlerState,
    EventHandlerSuspension,
};
pub use event_publish::{EventPublishOutcome, EventPublished};
pub use event_read::{
    EventReadAfter, EventReadEvent, EventReadOutcome, EventReadPage, TypedEvent, TypedEventCaller,
};
pub use event_subscription::{
    EventReadyInput, EventSubscriptionDeliveryRun, EventSubscriptionState, EventSubscriptionUpdate,
    EventSubscriptionView,
};
pub use extension_secret::{SecretSettingScope, SecretSettingState, SecretSettingView};
use fs2::FileExt;
pub use harness_binding::{
    HarnessActivationCommit, HarnessActivationStart, HarnessBinding, HarnessInputDispatch,
    PreparedHarnessActivation,
};
pub use history_owner::turn_order::TurnTimelineStatus;
pub use history_owner::{AgentHistoryForkAccess, CommittedTurnFact, TurnFactProvenance};
pub(crate) use host_operation::sources::{source_job_snapshot_in, source_wake_matches_in};
pub use host_operation::sources::{SourceJob, SourceJobState};
pub use host_operation::{
    AgentCancelReceipt, AgentCancelStart, AgentCreateReceipt, AgentCreateState, AgentSendStart,
    EventWake, EventWakeSelection, FiniteAckClaim, FiniteCancelClaim, FiniteControlAuthority,
    FiniteSendAuthority, FiniteSendClaim, FiniteSendEnqueue, HostControlStart,
    HostOperationReceipt, PairedMember, PendingChildSend, PendingFiniteSend, PreparedAgentCancel,
    PreparedAgentSend, PreparedEventPublication, PreparedFiniteAck, PreparedFiniteCancel,
    PreparedFiniteSend, PublishedFollowup, SendReceiptMetadata, SettledTrialFacts,
};
pub use identity_continuity::*;
pub use job_exposure::{
    FiniteExposure, FiniteExposureState, FiniteLayoutRecovery, FiniteProcessLaunch,
    HostTurnListing, JobRootPager, PreparedRootPage, PreparedTurnTimeline, TurnPageDecision,
    TurnTimelineItem, TurnTimelinePage,
};
pub use journal::{same_retry_destination, SessionHandle, SessionOperationGuard};
pub use model_agent_pause::{
    model_agent_pause_id, ModelAgentPauseFact, ModelAgentPauseRequest, ModelAgentPauseState,
};
pub use model_process::{
    model_process_intent_id, ModelProcessAction, ModelProcessFact, ModelProcessProvenance,
    ModelProcessRequest, ModelProcessState,
};
#[cfg(feature = "multiplayer")]
pub use multiplayer::*;
pub use oauth_connector::*;
pub use observation::{
    finite_job_snapshot, ChildObservation, ChildTurnKeys, ObservationCaller, ObservationOutcome,
    ObservationValue, SnapshotContent, MAX_OBSERVATION_WAIT_MS, OBSERVATION_CURSOR_BYTES,
};
pub use oidc_login::*;
#[cfg(feature = "pipelines")]
pub use pipelines::*;
pub use policy_admission::{
    PolicyAdmissionFact, PolicyAdmissionRequest, PolicyAdmissionState, PolicyAdmissionSubject,
};
pub use principal_groups::*;
pub use provider_credentials::*;
pub use queue_execution::{QueueExecutionPermit, QueueRootWait};
pub use remote_start::RemoteStartPolicyAdmission;
pub use remote_view::*;
pub use resources::sponsored_fork;
pub use resources::{
    AwNetPeerInfo, DomainFederationInfo, DomainInfo, DomainSummary, FederationLeaseInfo, FleetInfo,
    FleetMemberInfo, FleetOperationInfo, FleetOperationMemberInfo, FleetOperationSnapshot,
    MachineInfo, MetadataCaller, PeerSessionPlacement, ProjectScope, ProjectSummary,
    RemoteSessionExecutionInfo, RemoteSessionRef, SessionExecutionTarget, WorkspaceInfo,
    WorkspaceKind,
};
#[cfg(feature = "routing")]
pub use routing::*;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
pub use sandbox_owner::layout_process::FiniteProcessLayoutUse;
pub use sandbox_owner::layout_use::SandboxLayoutUse;
pub use sandbox_owner::source_bindings::{SandboxAttachmentIntent, VersionedSourceBinding};
pub use sandbox_owner::{
    EffectiveSourceBinding, InspectedSandboxAttachment, InspectedSandboxCreate,
    NativeTurnReconciliation, PreparedSandboxAttachment, PreparedSandboxCreate,
    PreparedSandboxEffect, SandboxAttachment, SandboxCreateFrom, SandboxCreateSources,
    SandboxEffectAuthority, SandboxEffectLaunch, SandboxEffectLease, SandboxEffectOrigin,
    SandboxEffectOutcome, SandboxEffectPlan, SandboxEffectRequest, SandboxExecution,
    SandboxGrantObservation, SandboxGrantPolicy, SandboxGrantStatus, SandboxGraphNodeRecovery,
    SandboxLifecycle, SandboxMaterializationRequest, SandboxPolicyEvidence,
    SandboxRecoverySelection, SandboxReleaseIntent, SandboxSnapshot, SandboxSourceGrant,
    SandboxSourceRelease, SandboxToolRecovery, SandboxToolRecoverySelection,
    SandboxToolTerminalRef, SourceBindingCompatibility, SourceBindingSummary,
    SourceTurnReconciliation,
};
#[cfg(feature = "pipelines")]
pub use schedules::*;
pub use secret_custody_inventory::ActiveSecretCustodyInventory;
pub use secret_store::*;
pub use session_participation::{
    SessionParticipationAction, SessionParticipationEvidence, SessionParticipationPermissions,
};
use sha2::{Digest, Sha256};
pub use source_barrier::{SourceMutationBarrier, SourceMutationOutcome, SourceMutationSet};
pub use source_compatibility::{SourceCompatibility, SourceDependencyKind, SourceDriverDependency};
pub use source_metadata::{
    CheckpointMetadata, SandboxMetadata, SourceDescription, SourceMetadataApproval,
    SourceMetadataRef, SourceMetadataSelection, SourceMetadataSpec, SourceMetadataView,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex, MutexGuard},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
pub use subagents::*;
pub use turn_observation::{
    AgentBranchActivity, AgentTurnResult, AgentTurnView, TurnAttachment, TurnStatus,
    MAX_TURN_ANSWER_BYTES,
};
pub use types::*;
pub use vault_grants::{
    VaultBindingSelection, VaultGrantAuthority, VaultGrantPolicy, VaultGrantStatus,
    VaultGrantSummary, VaultGrantTarget, VaultGrantView, VaultProcessProjectionClaim,
    VaultProviderDependency, VaultSetOutcome, VaultSetRequest,
};
pub use vault_signing::{
    SigningBroker, SigningProcessBroker, SigningProcessProof, SigningVaultProvider,
    SIGNING_BROKER_SOCKET_ENV, SIGNING_PROOF_ENV, SIGNING_PROOF_FILE_ENV, SIGNING_PROOF_SOCKET_ENV,
};
pub use workflow_history::*;
pub use workspace_replica::*;
pub use workspace_writer::{SourceCaller, WorkspaceWriterEventInfo, WorkspaceWriterInfo};

pub const SCHEMA: &str = include_str!("../migrations/001_initial.sql");
pub const MAX_EXPORT_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_SESSION_NODES: usize = 10_000;
pub const CONTEXT_SCHEMA: &str = include_str!("../migrations/002_context_flow.sql");
pub const DURABLE_RUNTIME_SCHEMA: &str = include_str!("../migrations/003_durable_runtime.sql");
pub const DOMAIN_WORKSPACE_SCHEMA: &str =
    include_str!("../migrations/004_domains_workspaces_fleets.sql");
pub const PEER_REMOTE_SESSION_SCHEMA: &str =
    include_str!("../migrations/005_peer_remote_sessions.sql");
pub const FLEET_OPERATION_SCHEMA: &str = include_str!("../migrations/006_fleet_operations.sql");
pub const FEDERATION_LEASE_SCHEMA: &str = include_str!("../migrations/007_federation_leases.sql");
pub const SEMANTIC_SYNC_SCHEMA: &str = include_str!("../migrations/008_semantic_sync.sql");
pub const REMOTE_SESSION_EXECUTION_SCHEMA: &str =
    include_str!("../migrations/009_remote_session_execution.sql");
pub const SEMANTIC_MATERIALIZATION_SCHEMA: &str =
    include_str!("../migrations/010_semantic_materialization.sql");
pub const DOMAIN_AUTHORITY_SCHEMA: &str = include_str!("../migrations/011_domain_authority.sql");
pub const DOMAIN_AUTHORITY_REPLICA_SCHEMA: &str =
    include_str!("../migrations/012_domain_authority_replica.sql");
pub const WORKSPACE_WRITER_SCHEMA: &str =
    include_str!("../migrations/013_workspace_writer_epochs.sql");
pub const WORKSPACE_REPLICA_SCHEMA: &str =
    include_str!("../migrations/014_workspace_replica_handoff.sql");
pub const IDENTITY_CONTINUITY_SCHEMA: &str =
    include_str!("../migrations/015_identity_continuity.sql");
pub const AUTH_SECRET_STORE_SCHEMA: &str = include_str!("../migrations/016_auth_secret_store.sql");
pub const OIDC_OAUTH_SCHEMA: &str = include_str!("../migrations/017_oidc_oauth.sql");
pub const MATERIALIZED_CONTEXT_SCHEMA: &str =
    include_str!("../migrations/018_materialized_context.sql");
pub const SQLITE_COORDINATION_SCHEMA: &str =
    include_str!("../migrations/019_sqlite_coordination.sql");
pub const TRUSTED_LOCAL_DIRECT_SCHEMA: &str =
    include_str!("../migrations/020_trusted_local_direct.sql");
pub const MULTIPLAYER_DRAFT_SCHEMA: &str = include_str!("../migrations/021_multiplayer_drafts.sql");
pub const PIPELINE_SCHEMA: &str = include_str!("../migrations/022_pipelines.sql");
pub const COORDINATION_SHAPE_REPAIR_SCHEMA: &str =
    include_str!("../migrations/023_coordination_shape_repair.sql");
pub const ROUTING_AFFINITY_SCHEMA: &str = include_str!("../migrations/024_routing_affinity.sql");
pub const SUBAGENT_SCHEMA: &str = include_str!("../migrations/025_subagents.sql");
pub const SUBAGENT_EXECUTION_SCHEMA: &str =
    include_str!("../migrations/026_subagent_execution_bindings.sql");
pub const DELEGATION_BUDGET_SCHEMA: &str = include_str!("../migrations/027_delegation_budgets.sql");
pub const RECURSIVE_SUBAGENT_SCHEMA: &str =
    include_str!("../migrations/028_recursive_subagents.sql");
pub const CHILD_ROUTING_SCHEMA: &str = include_str!("../migrations/029_child_routing.sql");
pub const TEAM_TOPOLOGY_SCHEMA: &str = include_str!("../migrations/030_team_topology.sql");
pub const PLANNER_DAGS_SCHEMA: &str = include_str!("../migrations/031_planner_dags.sql");
pub const GUARDIAN_REVIEW_SCHEMA: &str = include_str!("../migrations/032_guardian_reviews.sql");
pub const PIPELINE_SCHEDULE_SCHEMA: &str = include_str!("../migrations/033_pipeline_schedules.sql");
pub const SHARED_SESSION_PARTICIPATION_SCHEMA: &str =
    include_str!("../migrations/034_shared_session_participation.sql");
pub const REMOTE_VIEW_TRUST_SCHEMA: &str = include_str!("../migrations/035_remote_view_trust.sql");
pub const RUNTIME_ADMISSION_INDEX_SCHEMA: &str =
    include_str!("../migrations/036_runtime_admission_indexes.sql");
pub const JOB_EXPOSURE_REPAIR_SCHEMA: &str =
    include_str!("../migrations/037_job_exposure_repair.sql");
pub const AGENT_OWNER_SCHEMA: &str = include_str!("../migrations/038_agent_owner.sql");
pub const DOMAIN_PRINCIPALS_SCHEMA: &str = include_str!("../migrations/039_domain_principals.sql");
pub const HISTORY_OWNER_SCHEMA: &str = include_str!("../migrations/040_history_owner.sql");
pub const SANDBOX_OWNER_SCHEMA: &str = include_str!("../migrations/041_sandbox_owner.sql");
pub const AGENT_INPUT_PLAN_SCHEMA: &str = include_str!("../migrations/042_agent_input_plan.sql");
pub const AGENT_INPUT_REPLAY_SCHEMA: &str =
    include_str!("../migrations/043_agent_input_replay.sql");
pub const EVENT_PROJECTION_SCHEMA: &str = include_str!("../migrations/044_event_projection.sql");
pub const EVENT_SOURCE_SCHEMA: &str = include_str!("../migrations/045_event_sources.sql");
pub const EVENT_READ_CURSOR_SCHEMA: &str = include_str!("../migrations/046_event_read_cursors.sql");
pub const EVENT_READ_PLACEMENT_SCHEMA: &str =
    include_str!("../migrations/047_event_read_placement.sql");
pub const EVENT_SUBSCRIPTION_SCHEMA: &str =
    include_str!("../migrations/048_event_subscriptions.sql");
pub const EVENT_INPUT_SCHEMA: &str = include_str!("../migrations/049_event_inputs.sql");
pub const EVENT_DISCLOSURE_CAUSAL_SCHEMA: &str =
    include_str!("../migrations/050_event_disclosure_causal.sql");
pub const CUSTOM_EVENT_SCHEMA: &str = include_str!("../migrations/051_custom_events.sql");
pub const EVENT_HANDLER_SCHEMA: &str = include_str!("../migrations/052_event_handlers.sql");
pub const EVENT_UNIVERSE_PLACEMENT_SCHEMA: &str =
    include_str!("../migrations/053_event_universe_placement.sql");
pub const EVENT_DELIVERY_CUTOVER_SCHEMA: &str =
    include_str!("../migrations/054_event_delivery_cutover.sql");
pub const SOURCE_BINDING_SCHEMA: &str = include_str!("../migrations/055_source_bindings.sql");
pub const CHECKPOINT_SCHEMA: &str = include_str!("../migrations/056_checkpoints.sql");
pub const CONSTRUCTION_RECEIPT_SCHEMA: &str =
    include_str!("../migrations/057_construction_receipts.sql");
pub const SANDBOX_GRANT_SCHEMA: &str = include_str!("../migrations/058_sandbox_grants.sql");
pub const VAULT_GRANT_SCHEMA: &str = include_str!("../migrations/059_vault_grants.sql");
const APPLICATION_ID: i64 = 0x41575333;
const PROJECT_CONSTRUCTION_ORIGIN_SCHEMA: &str =
    include_str!("../migrations/060_project_construction_origin.sql");
const HELD_SOURCE_BOUNDARY_SCHEMA: &str =
    include_str!("../migrations/061_held_source_boundary.sql");
const CONTEXT_DISCLOSURE_SCHEMA: &str = include_str!("../migrations/062_context_disclosure.sql");
const HARNESS_CANDIDATE_SCHEMA: &str = include_str!("../migrations/063_harness_candidates.sql");
const HARNESS_BINDING_SCHEMA: &str = include_str!("../migrations/064_harness_bindings.sql");
const PIPELINE_HARNESS_CONSTRAINT_SCHEMA: &str =
    include_str!("../migrations/065_pipeline_harness_constraints.sql");
const ROUTING_HARNESS_CONSTRAINT_SCHEMA: &str =
    include_str!("../migrations/066_routing_harness_constraints.sql");
const CONTEXT_HARNESS_QUIESCENCE_SCHEMA: &str =
    include_str!("../migrations/067_context_harness_quiescence.sql");
const AUXILIARY_HARNESS_QUIESCENCE_SCHEMA: &str =
    include_str!("../migrations/068_auxiliary_harness_quiescence.sql");
const PROMPT_CONTEXT_PROJECTION_SCHEMA: &str =
    include_str!("../migrations/069_prompt_context_projections.sql");
const PROMPT_CONTEXT_PREFIX_SCHEMA: &str =
    include_str!("../migrations/070_prompt_context_prefixes.sql");
const LATEST_SCHEMA_VERSION: i64 = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StoreMode {
    InMemory,
    OwnerLock,
    TrustedLocalDirect,
}

#[derive(Clone, Debug)]
pub struct TrustedLocalDirectOptions {
    pub heartbeat_ttl: Duration,
}

impl Default for TrustedLocalDirectOptions {
    fn default() -> Self {
        Self {
            heartbeat_ttl: Duration::from_secs(15),
        }
    }
}

pub(crate) struct Inner {
    pub conn: Mutex<Connection>,
    _lock: Option<File>,
    pub state_dir: Option<PathBuf>,
    /// Pin physical identity for native watchers even if this directory moves.
    #[cfg(target_os = "linux")]
    state_directory_handle: Option<File>,
    process: Mutex<Option<coordination::ProcessIdentity>>,
    chat_budgets: std::sync::OnceLock<Box<[aw_agent_core::budget::ChatBudget]>>,
    /// Commit boundary under exclusive ownership. Never a grant to execute.
    previous_owner_tail: store_scope::StorePos,
    harness_inputs: Mutex<harness_binding::LiveInputs>,
    /// AW-P6-10N: retain the original owner-private OS vault barrier for the
    /// FULL original maintenance lease lifetime (not merely SQL admission).
    /// Guarded with the existing SessionStore Arc so clones cannot silently
    /// reacquire/release each other's lease; the OS drops the File on process
    /// exit and all direct LocalSecretStore mutation handles check this lock.
    vault_maintenance: Mutex<Option<(LocalMaintenanceLease, File)>>,
    mode: StoreMode,
    heartbeat_stop: Option<mpsc::Sender<()>>,
    heartbeat_thread: Option<thread::JoinHandle<()>>,
    /// Ephemeral local wake accelerator for committed DL-200 Events.
    /// Durable truth and missed-wake recovery remain in the Event projection.
    event_wake: tokio::sync::watch::Sender<u64>,
    source_drivers: SourceDriverRegistry,
    source_limit: SourceSetLimit,
}
impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(stop) = self.heartbeat_stop.take() {
            let _ = stop.send(());
        }
        if let Some(handle) = self.heartbeat_thread.take() {
            let _ = handle.join();
        }
        let process = self.process.get_mut().ok().and_then(Option::take);
        if let (Some(process), Ok(conn)) = (process, self.conn.get_mut()) {
            let _ = coordination::stop_process(conn, &process);
        }
    }
}
#[derive(Clone)]
pub struct SessionStore {
    pub(crate) inner: Arc<Inner>,
}

/// Non-owning reference to this open Store. Cannot reopen it or select a successor.
#[derive(Clone)]
pub struct WeakSessionStore(std::sync::Weak<Inner>);

// Compare the original open owners, not their durable Store IDs or liveness.
impl PartialEq for WeakSessionStore {
    fn eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

impl Eq for WeakSessionStore {}

impl WeakSessionStore {
    pub fn upgrade(&self) -> Option<SessionStore> {
        self.0.upgrade().map(|inner| SessionStore { inner })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchNavigationInfo {
    pub id: String,
    pub name: String,
    pub parent_name: Option<String>,
}

pub(crate) struct StoreConnectionGuard<'a> {
    conn: MutexGuard<'a, Connection>,
    process: Option<coordination::ProcessIdentity>,
    access_lease: Option<LocalCoordinationLease>,
}

impl Deref for StoreConnectionGuard<'_> {
    type Target = Connection;
    fn deref(&self) -> &Self::Target {
        &self.conn
    }
}
impl DerefMut for StoreConnectionGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.conn
    }
}
impl Drop for StoreConnectionGuard<'_> {
    fn drop(&mut self) {
        if let (Some(process), Some(lease)) = (self.process.as_ref(), self.access_lease.as_ref()) {
            let _ = coordination::settle_scope_lease(&mut self.conn, process, lease, false);
        }
    }
}
fn sqlite_error_detail(error: &rusqlite::Error) -> String {
    fn bounded(value: &str) -> String {
        let mut out = value
            .chars()
            .filter(|ch| !ch.is_control())
            .take(240)
            .collect::<String>();
        if value.chars().filter(|ch| !ch.is_control()).count() > 240 {
            out.push('…');
        }
        out
    }

    match error {
        rusqlite::Error::SqliteFailure(code, message) => {
            let message = message
                .as_deref()
                .map(bounded)
                .filter(|value| !value.is_empty())
                .map(|value| format!(": {value}"))
                .unwrap_or_default();
            format!(
                "SQLite {:?} (extended code {}){message}; no automatic replay",
                code.code, code.extended_code
            )
        }
        rusqlite::Error::QueryReturnedNoRows => {
            "SQLite query returned no row where a durable record was required; no automatic replay"
                .into()
        }
        rusqlite::Error::InvalidColumnName(name) => format!(
            "SQLite stored schema is missing expected column {}; no automatic replay",
            bounded(name)
        ),
        rusqlite::Error::InvalidParameterName(name) => format!(
            "SQLite statement used invalid parameter {}; no automatic replay",
            bounded(name)
        ),
        rusqlite::Error::IntegralValueOutOfRange(index, _) => format!(
            "SQLite integer at column {index} is outside the supported range; no automatic replay"
        ),
        rusqlite::Error::FromSqlConversionFailure(index, ty, source) => format!(
            "SQLite value conversion failed at column {index} ({ty:?}): {}; no automatic replay",
            bounded(&source.to_string())
        ),
        rusqlite::Error::Utf8Error(_) =>
            "SQLite stored text is not valid UTF-8; no automatic replay".into(),
        rusqlite::Error::NulError(_) =>
            "SQLite value contained an unexpected NUL byte; no automatic replay".into(),
        rusqlite::Error::InvalidPath(_) =>
            "SQLite path could not be represented safely; no automatic replay".into(),
        rusqlite::Error::ExecuteReturnedResults =>
            "SQLite statement unexpectedly returned rows; no automatic replay".into(),
        rusqlite::Error::QueryReturnedMoreThanOneRow =>
            "SQLite query returned multiple rows where one durable record was required; no automatic replay".into(),
        rusqlite::Error::InvalidColumnIndex(index) => format!(
            "SQLite stored schema is missing expected column index {index}; no automatic replay"
        ),
        rusqlite::Error::InvalidColumnType(index, name, ty) => format!(
            "SQLite column {} at index {index} has unexpected type {ty:?}; no automatic replay",
            bounded(name)
        ),
        rusqlite::Error::StatementChangedRows(rows) => format!(
            "SQLite statement changed {rows} rows when exactly one durable row was expected; no automatic replay"
        ),
        rusqlite::Error::ToSqlConversionFailure(source) => format!(
            "SQLite parameter conversion failed: {}; no automatic replay",
            bounded(&source.to_string())
        ),
        rusqlite::Error::InvalidQuery =>
            "SQLite statement shape was invalid for this durable operation; no automatic replay".into(),
        rusqlite::Error::UnwindingPanic =>
            "SQLite user callback panicked; no automatic replay".into(),
        rusqlite::Error::MultipleStatement =>
            "SQLite durable operation unexpectedly contained multiple statements; no automatic replay".into(),
        rusqlite::Error::InvalidParameterCount(given, expected) => format!(
            "SQLite statement received {given} parameters but expected {expected}; no automatic replay"
        ),
        rusqlite::Error::SqliteSingleThreadedMode =>
            "SQLite library is configured for single-threaded use and cannot open this durable store safely; no automatic replay".into(),
        _ => format!(
            "SQLite operation failed ({}) before an external effect; no automatic replay",
            bounded(&error.to_string())
        ),
    }
}

const SQLITE_BUSY: &str =
    "SQLite busy/locked; retry transaction acquisition explicitly; no external effect was replayed";

pub(crate) fn db<T>(v: rusqlite::Result<T>) -> Result<T> {
    v.map_err(|e| match &e {
        rusqlite::Error::SqliteFailure(code, _)
            if matches!(
                code.code,
                rusqlite::ffi::ErrorCode::DatabaseBusy | rusqlite::ffi::ErrorCode::DatabaseLocked
            ) =>
        {
            Error::Conflict(SQLITE_BUSY)
        }
        _ => Error::StorageDetail(sqlite_error_detail(&e)),
    })
}

#[cfg(test)]
mod sqlite_error_diagnostic_tests {
    use super::*;

    #[test]
    fn sqlite_constraint_errors_keep_bounded_actionable_detail() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE t(id INTEGER PRIMARY KEY, value TEXT UNIQUE);")
            .unwrap();
        conn.execute("INSERT INTO t(value) VALUES('bird')", [])
            .unwrap();
        let error = conn
            .execute("INSERT INTO t(value) VALUES('bird')", [])
            .unwrap_err();
        let detail = sqlite_error_detail(&error);
        assert!(detail.starts_with("SQLite "));
        assert!(detail.contains("extended code"));
        assert!(detail.contains("no automatic replay"));
        assert!(detail.len() < 512);
        assert!(!detail.chars().any(char::is_control));
    }

    #[test]
    fn sqlite_non_native_conversion_errors_do_not_collapse_to_generic_message() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE t(value TEXT); INSERT INTO t(value) VALUES('bird');")
            .unwrap();
        let error = conn
            .query_row("SELECT value FROM t", [], |row| row.get::<_, i64>(0))
            .unwrap_err();
        let detail = sqlite_error_detail(&error);
        assert!(detail.contains("conversion") || detail.contains("unexpected type"));
        assert!(!detail.starts_with("SQLite operation failed before"));
        assert!(detail.contains("no automatic replay"));
    }
}

#[cfg(test)]
mod workspace_navigation_regressions {
    use super::*;

    fn binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/fixture"),
            tool_root: PathBuf::from("/fixture"),
            system_prompt: String::new(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    #[test]
    fn branch_navigation_infers_nested_fork_parentage() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("unix:fixture").unwrap();
        let (session, main) = store.create(&actor, "fixture", binding()).unwrap();
        let feature = store
            .fork(&actor, &session.id, "feature", &main.head)
            .unwrap();
        let feature_checkpoint = store
            .checkpoint(
                &actor,
                &session.id,
                &feature.id,
                feature.revision,
                "feature checkpoint",
            )
            .unwrap();
        store
            .fork(&actor, &session.id, "nested", &feature_checkpoint.head)
            .unwrap();
        let navigation = store.branch_navigation(&actor, &session.id).unwrap();
        let parent = |name: &str| {
            navigation
                .iter()
                .find(|branch| branch.name == name)
                .and_then(|branch| branch.parent_name.as_deref())
        };
        assert_eq!(parent("feature"), Some("main"));
        assert_eq!(parent("nested"), Some("feature"));
    }

    #[test]
    fn autonomous_session_classification_uses_durable_operation_kind() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("unix:fixture").unwrap();
        let (session, main) = store.create(&actor, "fixture", binding()).unwrap();
        assert!(!store.session_is_autonomous(&actor, &session.id).unwrap());
        {
            let c = store.connection().unwrap();
            c.execute(
                "INSERT INTO llm_operations(id,session_id,origin_branch_id,origin_head,origin_revision,prompt_node,actor,identity_json,retry_policy_json,kind,state,created_at,origin_writer_epoch) VALUES('op_fixture',?1,?2,?3,?4,NULL,?5,'{}','{}','autonomous','completed',?6,1)",
                params![session.id, main.id, main.head, main.revision, actor.as_str(), now()],
            )
            .unwrap();
        }
        assert!(store.session_is_autonomous(&actor, &session.id).unwrap());
    }
}

fn json_encode_error(_: serde_json::Error) -> Error {
    Error::Storage("cannot encode session record")
}
pub(crate) fn json<T: serde::Serialize>(v: &T) -> Result<String> {
    serde_json::to_string(v).map_err(json_encode_error)
}
pub(crate) fn decode<T: serde::de::DeserializeOwned>(s: &str) -> Result<T> {
    serde_json::from_str(s).map_err(|_| Error::Storage("invalid or unsupported stored record"))
}
fn is_sha256_id(value: &str, prefix: &str) -> bool {
    value.strip_prefix(prefix).is_some_and(|digest| {
        digest.len() == 64
            && digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}
pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros()
        .min(i64::MAX as u128) as i64
}
pub(crate) fn id(prefix: &str) -> Result<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|_| Error::Storage("OS randomness unavailable"))?;
    Ok(format!(
        "{prefix}_{}",
        b.iter().map(|n| format!("{n:02x}")).collect::<String>()
    ))
}
pub(crate) fn label(s: &str, max: usize) -> Result<()> {
    if s.trim().is_empty() || s.len() > max || s.chars().any(char::is_control) {
        Err(Error::Config("invalid bounded display label".into()))
    } else {
        Ok(())
    }
}
pub(crate) fn key(binding: &SessionBinding) -> Result<String> {
    tool_root_key(&binding.tool_root)
}

fn tool_root_key(root: &Path) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(json(&root)?.as_bytes())))
}
pub fn stable_user_principal(user_id: &str) -> Result<PrincipalId> {
    if !user_id.starts_with("usr_")
        || user_id.len() > 96
        || !user_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(Error::Config("invalid stable aw user ID".into()));
    }
    PrincipalId::new(format!("user:{user_id}"))
}

pub(crate) fn user_binding_for_principal(
    conn: &Connection,
    principal: &PrincipalId,
) -> Result<Option<(String, bool)>> {
    if let Some(user_id) = principal.as_str().strip_prefix("user:") {
        return db(conn
            .query_row(
                "SELECT user_id,status='active' FROM users WHERE user_id=?1",
                [user_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional());
    }
    db(conn
        .query_row(
            "SELECT i.user_id,(i.status='active' AND u.status='active') FROM user_identities i JOIN users u ON u.user_id=i.user_id WHERE i.external_key=?1",
            [principal.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional())
}

pub(crate) fn user_for_principal(
    conn: &Connection,
    principal: &PrincipalId,
) -> Result<Option<String>> {
    Ok(user_binding_for_principal(conn, principal)?
        .and_then(|(user, active)| active.then_some(user)))
}

pub(crate) fn same_user(conn: &Connection, a: &PrincipalId, b: &PrincipalId) -> Result<bool> {
    if a == b {
        return Ok(match user_binding_for_principal(conn, a)? {
            Some((_user, active)) => active,
            None => true,
        });
    }
    let a_user = user_for_principal(conn, a)?;
    let b_user = user_for_principal(conn, b)?;
    Ok(a_user.is_some() && a_user == b_user)
}

pub(crate) fn session_owner_user(conn: &Connection, session: &str) -> Result<String> {
    db(conn
        .query_row(
            "SELECT owner_user_id FROM sessions WHERE id=?1",
            [session],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional())?
    .flatten()
    .ok_or(Error::Denied("session unavailable or not permitted"))
}

pub(crate) fn principal_is_session_owner(
    conn: &Connection,
    session: &str,
    actor: &PrincipalId,
) -> Result<bool> {
    let Some(actor_user) = user_for_principal(conn, actor)? else {
        return Ok(false);
    };
    Ok(session_owner_user(conn, session)? == actor_user)
}

pub(crate) fn authorize(
    conn: &Connection,
    session: &str,
    actor: &PrincipalId,
    append: bool,
) -> Result<()> {
    let row: Option<(String, Option<String>)> = db(conn
        .query_row(
            "SELECT owner,owner_user_id FROM sessions WHERE id=?1",
            [session],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional())?;
    let Some((owner, owner_user_id)) = row else {
        return Err(Error::Denied("session unavailable or not permitted"));
    };
    let actor_user = user_for_principal(conn, actor)?;
    history_owner::source::require_session_principal(
        conn,
        session,
        "user",
        actor_user.as_deref().unwrap_or(""),
    )?;
    if match owner_user_id.as_deref() {
        Some(owner_user) => actor_user.as_deref() == Some(owner_user),
        None => owner == actor.as_str(),
    } {
        return Ok(());
    }
    let can: Option<i64> = if let Some(user_id) = actor_user.as_deref() {
        db(conn
            .query_row(
                "SELECT max(can_append) FROM members WHERE session_id=?1 AND (principal_user_id=?2 OR (principal_user_id IS NULL AND principal=?3))",
                params![session, user_id, actor.as_str()],
                |r| r.get(0),
            )
            .optional())?
            .flatten()
    } else {
        db(conn
            .query_row(
                "SELECT can_append FROM members WHERE session_id=?1 AND principal=?2 AND principal_user_id IS NULL",
                params![session, actor.as_str()],
                |r| r.get(0),
            )
            .optional())?
    };
    if can.is_some_and(|v| !append || v == 1) {
        return Ok(());
    }
    if !append {
        if let Some(user_id) = actor_user.as_deref() {
            let participates: bool = db(conn.query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM session_participation_grants
                    WHERE session_id=?1 AND user_id=?2
                      AND status='active' AND can_view=1
                )",
                params![session, user_id],
                |row| row.get(0),
            ))?;
            if participates {
                return Ok(());
            }
        }
    }
    #[cfg(feature = "multiplayer")]
    if !append && multiplayer::draft_read_authorized_in(conn, session, actor)? {
        return Ok(());
    }
    Err(Error::Denied("session unavailable or not permitted"))
}

pub(crate) fn ensure_user_for_principal(
    conn: &Connection,
    principal: &PrincipalId,
) -> Result<String> {
    if let Some((existing, active)) = user_binding_for_principal(conn, principal)? {
        if active {
            return Ok(existing);
        }
        return Err(Error::Denied(
            "principal is bound to an inactive or revoked stable aw user",
        ));
    }
    if principal.as_str().starts_with("user:") {
        return Err(Error::Denied(
            "stable aw user principal is unknown on this authority",
        ));
    }
    let user = id("usr")?;
    let identity = id("ident")?;
    let realm = principal
        .as_str()
        .strip_prefix("internal:")
        .and_then(|s| s.split(':').next())
        .filter(|s| !s.is_empty())
        .unwrap_or("local");
    db(conn.execute("INSERT INTO users(user_id,realm_id,status,display_json,security_epoch,created_at) VALUES(?1,?2,'active',?3,1,?4)",params![user,realm,json(&serde_json::json!({"principal":principal.as_str()}))?,now()]))?;
    db(conn.execute("INSERT INTO user_identities(identity_id,user_id,kind,external_key,verified_at,status) VALUES(?1,?2,'legacy_principal',?3,?4,'active')",params![identity,user,principal.as_str(),now()]))?;
    Ok(user)
}

/// Latest immutable fact per request without copying old receipts.
fn current_facts<'a, T>(
    facts: &'a [T],
    id: impl Fn(&'a T) -> &'a str + 'a,
) -> impl Iterator<Item = &'a T> {
    let mut seen = BTreeSet::new();
    facts.iter().rev().filter(move |fact| seen.insert(id(fact)))
}

/// Fold facts in audit order. A newer nonmatch supersedes an older match.
fn retain_current_fact<T>(
    state: &mut BTreeMap<String, T>,
    fact: T,
    id: impl FnOnce(&T) -> &str,
    keep: impl FnOnce(&T) -> bool,
) {
    let id = id(&fact);
    if keep(&fact) {
        state.insert(id.to_owned(), fact);
    } else {
        state.remove(id);
    }
}

/// An original Actor audit ledger and its independent decoding budget.
struct ActorAudit {
    action: &'static str,
    limit: usize,
    overflow: &'static str,
    invalid_data: &'static str,
}

impl ActorAudit {
    fn count_row(&self, count: &mut usize) -> Result<()> {
        if *count == self.limit {
            return Err(Error::Limit(self.overflow));
        }
        *count += 1;
        Ok(())
    }

    fn decode<T: serde::de::DeserializeOwned>(
        &self,
        row: &rusqlite::Row<'_>,
        column: usize,
    ) -> Result<T> {
        let encoded = db(row.get_ref(column))?
            .as_str()
            .map_err(|_| Error::Storage(self.invalid_data))?;
        decode(encoded)
    }

    fn scan<T: serde::de::DeserializeOwned>(
        &self,
        conn: &Connection,
        session: &str,
        mut visit: impl FnMut(T),
    ) -> Result<()> {
        self.scan_indexed(conn, session, |_, fact| {
            visit(fact);
            Ok(())
        })?;
        Ok(())
    }

    /// Zero-based audit order and total rows, including facts the caller discards.
    fn scan_indexed<T: serde::de::DeserializeOwned>(
        &self,
        conn: &Connection,
        session: &str,
        mut visit: impl FnMut(usize, T) -> Result<()>,
    ) -> Result<usize> {
        let mut query = db(conn.prepare_cached(
            "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2 ORDER BY seq LIMIT ?3",
        ))?;
        let mut rows = db(query.query(params![session, self.action, self.limit + 1]))?;
        let mut count = 0;
        while let Some(row) = db(rows.next())? {
            let position = count;
            self.count_row(&mut count)?;
            visit(position, self.decode(row, 0)?)?;
        }
        Ok(count)
    }
}

/// Request IDs and sender sequences stay reserved by historical Actor facts.
struct ActorSenderHistory<'a> {
    sender: &'a str,
    request_id: Option<&'a str>,
    request_used: bool,
    last_message_id: u64,
}

impl<'a> ActorSenderHistory<'a> {
    fn new(sender: &'a str, request_id: Option<&'a str>) -> Self {
        Self {
            sender,
            request_id,
            request_used: false,
            last_message_id: 0,
        }
    }

    fn record(&mut self, request_id: &str, sender: &str, sequence: u64) {
        self.record_sequence(request_id, if self.sender == sender { sequence } else { 0 });
    }

    fn record_sequence(&mut self, request_id: &str, sequence: u64) {
        self.request_used |= self.request_id == Some(request_id);
        self.last_message_id = self.last_message_id.max(sequence);
    }

    fn scan_input_and_control(&mut self, c: &Connection, session: &str) -> Result<()> {
        if !self.request_used {
            actor_admission::scan_sender_history(c, session, self)?;
        }
        if !self.request_used {
            actor_control::scan_sender_history(c, session, self)?;
        }
        Ok(())
    }
}

pub(crate) fn audit(
    conn: &Connection,
    session: &str,
    actor: &PrincipalId,
    action: &str,
    data: serde_json::Value,
) -> Result<()> {
    audit_with_security_metadata(conn, session, actor, action, data, None)
}

/// Owner-private receipt data need not be copied into security audit metadata.
pub(crate) fn audit_with_security_metadata(
    conn: &Connection,
    session: &str,
    actor: &PrincipalId,
    action: &str,
    data: serde_json::Value,
    security_metadata: Option<serde_json::Value>,
) -> Result<()> {
    append_audit(
        conn,
        AuditOrigin::Session(session),
        actor,
        action,
        data,
        security_metadata,
    )
}

pub(crate) enum AuditOrigin<'a> {
    Session(&'a str),
    Project(&'a str),
}

pub(crate) fn append_audit(
    conn: &Connection,
    origin: AuditOrigin<'_>,
    actor: &PrincipalId,
    action: &str,
    data: serde_json::Value,
    security_metadata: Option<serde_json::Value>,
) -> Result<()> {
    let created = now();
    let encoded = json(&data)?;
    let security_metadata = security_metadata.as_ref().map(json).transpose()?;
    let security_data = security_metadata.as_deref().unwrap_or(&encoded);
    let (kind, reference) = match origin {
        AuditOrigin::Session(session) => {
            // Keep the ordinary Session writer compatible with old schema
            // migration and repair paths.
            db(conn.execute(
                "INSERT INTO audit(session_id,actor,action,data_json,created_at) VALUES(?1,?2,?3,?4,?5)",
                params![session, actor.as_str(), action, encoded, created],
            ))?;
            ("session", session)
        }
        AuditOrigin::Project(project) => {
            db(conn.execute(
                "INSERT INTO audit(project_ref,actor,action,data_json,created_at) VALUES(?1,?2,?3,?4,?5)",
                params![project, actor.as_str(), action, encoded, created],
            ))?;
            ("project", project)
        }
    };
    let user = ensure_user_for_principal(conn, actor)?;
    let store: String = db(conn.query_row(
        "SELECT value FROM store_meta WHERE key='store_id'",
        [],
        |r| r.get(0),
    ))?;
    db(conn.execute("INSERT INTO security_audit_events(audit_id,store_id,realm_id,actor_user_id,action,resource_type,resource_id,outcome,metadata_json,created_at) SELECT ?1,?2,u.realm_id,?3,?4,?5,?6,'allowed',?7,?8 FROM users u WHERE u.user_id=?3",params![id("audit")?,store,user,action,kind,reference,security_data,created]))?;
    Ok(())
}

fn existing_private_state_directory(directory: &Path) -> Result<PathBuf> {
    if !directory.exists() {
        return Err(Error::Config(
            "trusted-local direct mode requires an existing initialized state directory".into(),
        ));
    }
    aw_platform::validate_private_dir(directory).map_err(|_| {
        Error::Denied("state directory requires platform-verified owner-only private custody")
    })?;
    directory.canonicalize().map_err(Into::into)
}

fn ensure_supported_local_filesystem(directory: &Path) -> Result<()> {
    if !aw_platform::trusted_direct_filesystem_supported(directory)? {
        return Err(Error::Denied(
            "trusted-local direct SQLite requires a supported local filesystem; use owner/service mode for network, FUSE, clustered or unknown filesystems",
        ));
    }
    Ok(())
}

const QUARANTINED: &str = "cold-restored State requires independent owner activation review; no automatic Actor, Queue, paid or Tool replay";

fn reject_cold_directory(directory: &Path) -> Result<()> {
    // A composite is not a live State or a standalone SQLite backup.
    if let Some(name) = directory.file_name().and_then(|s| s.to_str()) {
        if (name.starts_with("aw-composite-") && directory.join("manifest.json").try_exists()?)
            || (name.starts_with(".aw-internal-") && name.ends_with(".partial"))
        {
            return Err(Error::Denied(
                "composite archive requires offline inspection",
            ));
        }
    }
    match fs::symlink_metadata(directory.join(".aw-cold-restore-pending")) {
        Ok(_) => return Err(Error::Denied(QUARANTINED)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(Error::Io(error)),
    }
    Ok(())
}

fn reject_unapproved_cold_restore(directory: &Path) -> Result<()> {
    reject_cold_directory(directory)?;
    // AW-P6-10T: a removed FILE marker is not activation. Independently
    // refuse persistent original SQLite evidence BEFORE opening owner.lock,
    // registering a Process, migrating schema or running recovery. New empty
    // stores (no SQLite yet) and legitimately old schemas (no store_meta yet)
    // retain original initialization behavior. This is a READ-ONLY probe.
    let database = directory.join("sessions.sqlite3");
    match fs::symlink_metadata(&database) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(Error::Io(error)),
        Ok(metadata) if !metadata.is_file() || metadata.file_type().is_symlink() => {
            return Err(Error::Denied(
                "unsafe owner SQLite file before quarantine check",
            ));
        }
        Ok(_) => {}
    }
    let handle = aw_platform::open_private_existing(&database, false)?;
    drop(handle);
    let connection = db(Connection::open_with_flags(
        &database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ))?;
    reject_quarantined_image(&connection)
}

// Check the actual connection, including the private staging image before
// same-Store restore can mint a Process. Marker contents never grant consent.
fn reject_quarantined_image(connection: &Connection) -> Result<()> {
    let has_meta: bool = db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='store_meta')",
        [],
        |row| row.get(0),
    ))?;
    if has_meta
        && db(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM store_meta WHERE key='cold_restore_quarantine')",
            [],
            |row| row.get::<_, bool>(0),
        ))?
    {
        return Err(Error::Denied(QUARANTINED));
    }
    Ok(())
}

fn open_existing_private_state_file(directory: &Path, name: &str) -> Result<File> {
    aw_platform::open_private_existing(&directory.join(name), true).map_err(|_| {
        Error::Denied("state file requires platform-verified owner-only private custody")
    })
}

fn validate_private_sqlite_sidecars(directory: &Path) -> Result<()> {
    for suffix in ["-wal", "-shm", "-journal"] {
        let path = directory.join(format!("sessions.sqlite3{suffix}"));
        match aw_platform::open_private_existing(&path, false) {
            Ok(file) => drop(file),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(Error::Denied("unsafe SQLite sidecar")),
        }
    }
    Ok(())
}

fn configure_connection(c: &Connection) -> Result<()> {
    db(c.busy_timeout(Duration::from_millis(500)))?;
    db(c.execute_batch(
        "PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL; PRAGMA journal_mode=WAL;
         CREATE TEMP TABLE IF NOT EXISTS sandbox_layout_users (
             path TEXT PRIMARY KEY, users INTEGER NOT NULL CHECK(users>=0)
         ) WITHOUT ROWID;",
    ))?;
    Ok(())
}

fn validate_current_schema(c: &Connection) -> Result<()> {
    let version: i64 = db(c.pragma_query_value(None, "user_version", |r| r.get(0)))?;
    let app: i64 = db(c.pragma_query_value(None, "application_id", |r| r.get(0)))?;
    if version != LATEST_SCHEMA_VERSION || app != APPLICATION_ID {
        return Err(Error::Storage(
            "trusted-local direct mode requires the current aw schema; open once in owner mode to migrate",
        ));
    }
    let schema_epoch: String = db(c.query_row(
        "SELECT value FROM store_meta WHERE key='schema_epoch'",
        [],
        |r| r.get(0),
    ))?;
    let coordination_schema: String = db(c.query_row(
        "SELECT value FROM store_meta WHERE key='coordination_schema'",
        [],
        |r| r.get(0),
    ))?;
    if schema_epoch != LATEST_SCHEMA_VERSION.to_string() || coordination_schema != "2" {
        return Err(Error::Storage(
            "trusted-local direct mode found inconsistent schema/coordination metadata",
        ));
    }
    Ok(())
}

fn start_direct_heartbeat(
    database: PathBuf,
    process: coordination::ProcessIdentity,
    ttl: Duration,
) -> Result<(mpsc::Sender<()>, thread::JoinHandle<()>)> {
    let interval = ttl
        .checked_div(3)
        .unwrap_or(Duration::from_secs(1))
        .max(Duration::from_millis(100));
    let (stop_tx, stop_rx) = mpsc::channel();
    let handle = thread::Builder::new()
        .name("aw-store-heartbeat".into())
        .spawn(move || {
            let Ok(conn) = Connection::open(&database) else {
                return;
            };
            if configure_connection(&conn).is_err() || validate_current_schema(&conn).is_err() {
                return;
            }
            loop {
                match stop_rx.recv_timeout(interval) {
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let deadline = std::time::Instant::now() + interval;
                        loop {
                            match coordination::heartbeat_process(&conn, &process) {
                                Ok(_) => break,
                                Err(Error::Conflict(message))
                                    if message.starts_with("SQLite busy/locked")
                                        && std::time::Instant::now() < deadline =>
                                {
                                    match stop_rx.recv_timeout(Duration::from_millis(50)) {
                                        Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                                            return
                                        }
                                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                                    }
                                }
                                Err(_) => return,
                            }
                        }
                    }
                }
            }
        })
        .map_err(|_| Error::Storage("cannot start trusted-local heartbeat thread"))?;
    Ok((stop_tx, handle))
}

impl SessionStore {
    /// Retain the owner's identity without retaining its connection or lock.
    /// A live reference is not operation authority or evidence of an unchanged restore generation.
    pub fn downgrade(&self) -> WeakSessionStore {
        WeakSessionStore(Arc::downgrade(&self.inner))
    }

    /// Private directory must be owned by the current Unix user and inaccessible
    /// to other users. An advisory lock excludes a second aw owner. Not a defense
    /// against malicious same-UID code, network filesystems or a hostile OS.
    pub fn open(directory: &Path) -> Result<Self> {
        Self::open_with_sources(
            directory,
            SourceDriverRegistry::default(),
            SourceSetLimit::default(),
        )
    }

    /// Open with the trusted host's installed SourceDriver definitions and source bound.
    pub fn open_with_sources(
        directory: &Path,
        source_drivers: SourceDriverRegistry,
        source_limit: SourceSetLimit,
    ) -> Result<Self> {
        if !aw_platform::secure_private_files_supported() {
            return Err(Error::Config(
                "persistent store requires platform-verified owner-only private files".into(),
            ));
        }
        aw_platform::ensure_private_dir(directory).map_err(|_| {
            Error::Denied("state directory requires platform-verified owner-only private custody")
        })?;
        let directory = directory.canonicalize()?;
        #[cfg(target_os = "linux")]
        let state_directory_handle = Some(aw_platform::pin_private_directory(&directory)?);
        // Must reject BEFORE owner.lock / SQLite file creation/registration.
        reject_unapproved_cold_restore(&directory)?;
        let lock = aw_platform::open_private_rw_create(&directory.join("owner.lock"))
            .map_err(|_| Error::Denied("unsafe owner.lock custody"))?;
        FileExt::try_lock_exclusive(&lock).map_err(|_| {
            Error::Conflict(
                "another aw owner holds this store; use it or a separate state directory",
            )
        })?;
        let database = aw_platform::open_private_rw_create(&directory.join("sessions.sqlite3"))
            .map_err(|_| Error::Denied("unsafe SQLite database custody"))?;
        drop(database);
        validate_private_sqlite_sidecars(&directory)?;
        let mut conn = db(Connection::open(directory.join("sessions.sqlite3")))?;
        reject_quarantined_image(&conn)?;
        initialize(&mut conn)?;
        event_cutover::validate_audiences(&conn)?;
        source_compatibility::revalidate(&mut conn, &source_drivers, true)?;
        let previous_owner_tail = store_scope::StorePos::tail(&conn)?;
        let process = coordination::register_owner_process(&mut conn)?;
        let out = Self {
            inner: Arc::new(Inner {
                conn: Mutex::new(conn),
                _lock: Some(lock),
                state_dir: Some(directory),
                #[cfg(target_os = "linux")]
                state_directory_handle,
                process: Mutex::new(Some(process)),
                chat_budgets: Default::default(),
                previous_owner_tail,
                harness_inputs: Mutex::default(),
                vault_maintenance: Mutex::new(None),
                mode: StoreMode::OwnerLock,
                heartbeat_stop: None,
                heartbeat_thread: None,
                event_wake: tokio::sync::watch::channel(0).0,
                source_drivers,
                source_limit,
            }),
        };
        out.recover()?;
        Ok(out)
    }

    /// Explicit trusted-local multi-process store mode.
    ///
    /// This is intentionally separate from `open()`: it takes `owner.lock`
    /// shared (owner/service takes it exclusively), never creates/migrates a
    /// store, and accepts only the exact current schema in an already-private
    /// local state directory.
    /// Ordinary store calls are conservatively serialized across all persistent
    /// processes by the Phase-35 local access lease. Remote/network-mounted
    /// SQLite remains unsupported.
    pub fn open_trusted_local_direct(
        directory: &Path,
        options: TrustedLocalDirectOptions,
    ) -> Result<Self> {
        if options.heartbeat_ttl < Duration::from_secs(3)
            || options.heartbeat_ttl > Duration::from_secs(5 * 60)
        {
            return Err(Error::Config(
                "trusted-local heartbeat TTL must be between 3s and 5m".into(),
            ));
        }
        let directory = existing_private_state_directory(directory)?;
        #[cfg(target_os = "linux")]
        let state_directory_handle = Some(aw_platform::pin_private_directory(&directory)?);
        reject_unapproved_cold_restore(&directory)?;
        ensure_supported_local_filesystem(&directory)?;
        let lock = open_existing_private_state_file(&directory, "owner.lock")?;
        FileExt::try_lock_shared(&lock).map_err(|_| {
            Error::Conflict(
                "an aw owner/service process holds this store; trusted-local direct mode is a separate ownership mode",
            )
        })?;
        let database_file = open_existing_private_state_file(&directory, "sessions.sqlite3")?;
        drop(database_file);
        validate_private_sqlite_sidecars(&directory)?;
        let database_path = directory.join("sessions.sqlite3");
        let mut conn = db(Connection::open_with_flags(
            &database_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
        ))?;
        reject_quarantined_image(&conn)?;
        configure_connection(&conn)?;
        validate_current_schema(&conn)?;
        event_cutover::validate_audiences(&conn)?;
        let process =
            coordination::register_trusted_process(&mut conn, options.heartbeat_ttl, true)?;
        let heartbeat =
            start_direct_heartbeat(database_path, process.clone(), options.heartbeat_ttl);
        let (heartbeat_stop, heartbeat_thread) = match heartbeat {
            Ok(parts) => parts,
            Err(error) => {
                let _ = coordination::stop_process(&conn, &process);
                return Err(error);
            }
        };
        let out = Self {
            inner: Arc::new(Inner {
                conn: Mutex::new(conn),
                _lock: Some(lock),
                state_dir: Some(directory),
                #[cfg(target_os = "linux")]
                state_directory_handle,
                process: Mutex::new(Some(process)),
                chat_budgets: Default::default(),
                previous_owner_tail: Default::default(),
                harness_inputs: Mutex::default(),
                vault_maintenance: Mutex::new(None),
                mode: StoreMode::TrustedLocalDirect,
                heartbeat_stop: Some(heartbeat_stop),
                heartbeat_thread: Some(heartbeat_thread),
                event_wake: tokio::sync::watch::channel(0).0,
                // Direct hosts currently install no source drivers. Compatibility
                // remains fail-closed, but metadata stays readable.
                source_drivers: SourceDriverRegistry::default(),
                source_limit: SourceSetLimit::default(),
            }),
        };
        {
            let mut connection = out.connection()?;
            source_compatibility::revalidate(&mut connection, &out.inner.source_drivers, false)?;
        }
        out.recover()?;
        Ok(out)
    }

    /// In-memory backend for real SQLite tests; no process lock or disk guarantees.
    pub fn in_memory() -> Result<Self> {
        Self::in_memory_with_sources(SourceDriverRegistry::default(), SourceSetLimit::default())
    }

    pub fn in_memory_with_sources(
        source_drivers: SourceDriverRegistry,
        source_limit: SourceSetLimit,
    ) -> Result<Self> {
        let mut c = db(Connection::open_in_memory())?;
        initialize(&mut c)?;
        Ok(Self {
            inner: Arc::new(Inner {
                conn: Mutex::new(c),
                _lock: None,
                state_dir: None,
                #[cfg(target_os = "linux")]
                state_directory_handle: None,
                process: Mutex::new(None),
                chat_budgets: Default::default(),
                previous_owner_tail: Default::default(),
                harness_inputs: Mutex::default(),
                vault_maintenance: Mutex::new(None),
                mode: StoreMode::InMemory,
                heartbeat_stop: None,
                heartbeat_thread: None,
                event_wake: tokio::sync::watch::channel(0).0,
                source_drivers,
                source_limit,
            }),
        })
    }
    #[cfg(test)]
    fn open_coordinated_for_phase34_stress(directory: &Path, ttl: Duration) -> Result<Self> {
        // Test-only independent SQLite connection used for the Phase-34 raw
        // WAL/CAS adversarial matrix. Supported Phase-35 direct access uses
        // open_trusted_local_direct() and the shared outer owner.lock; this
        // helper intentionally bypasses that product boundary only under tests.
        let mut c = db(Connection::open(directory.join("sessions.sqlite3")))?;
        configure_connection(&c)?;
        validate_current_schema(&c)?;
        let process = coordination::register_stress_process(&mut c, ttl)?;
        Ok(Self {
            inner: Arc::new(Inner {
                conn: Mutex::new(c),
                _lock: None,
                state_dir: Some(directory.to_owned()),
                #[cfg(target_os = "linux")]
                state_directory_handle: Some(aw_platform::pin_private_directory(directory)?),
                process: Mutex::new(Some(process)),
                chat_budgets: Default::default(),
                previous_owner_tail: Default::default(),
                harness_inputs: Mutex::default(),
                vault_maintenance: Mutex::new(None),
                mode: StoreMode::TrustedLocalDirect,
                heartbeat_stop: None,
                heartbeat_thread: None,
                event_wake: tokio::sync::watch::channel(0).0,
                source_drivers: SourceDriverRegistry::default(),
                source_limit: SourceSetLimit::default(),
            }),
        })
    }

    /// Exact live Store owner identity, for composing host-owned capabilities.
    /// This is not a durable Store identifier or a resource grant.
    pub fn shares_owner(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    pub fn directory(&self) -> Option<&Path> {
        self.inner.state_dir.as_deref()
    }

    /// Scope private host grants to this exclusive owner and fence them on restore.
    pub fn owner_incarnation(&self) -> Result<(String, u64)> {
        if self.inner.mode != StoreMode::OwnerLock {
            return Err(Error::Denied("exclusive Store owner required"));
        }
        let connection = self.connection()?;
        let scope = store_scope::StoreScope::load(&connection)?;
        Ok((scope.id().as_str().to_owned(), scope.restore_generation()))
    }

    /// The original state directory to exclude from native file observation.
    /// The caller receives a duplicate of the open descriptor, so renames leave
    /// the exclusion attached to the same directory. Memory stores have none.
    #[cfg(target_os = "linux")]
    pub fn source_state_directory(&self) -> Result<Option<File>> {
        Ok(self
            .inner
            .state_directory_handle
            .as_ref()
            .map(File::try_clone)
            .transpose()?)
    }
    pub(crate) fn process_identity(&self) -> Result<Option<coordination::ProcessIdentity>> {
        self.inner.process.lock().map(|p| p.clone()).map_err(|_| {
            Error::Storage("local process identity lock poisoned; restart and inspect")
        })
    }
    pub(crate) fn trusted_local_direct(&self) -> bool {
        self.inner.mode == StoreMode::TrustedLocalDirect
    }

    pub(crate) fn event_wake_receiver(&self) -> tokio::sync::watch::Receiver<u64> {
        self.inner.event_wake.subscribe()
    }

    pub(crate) fn signal_event_wake(&self) {
        self.inner
            .event_wake
            .send_modify(|generation| *generation = generation.wrapping_add(1));
    }

    /// Wake process-local readers only after their authoritative changes commit.
    fn commit_and_wake(&self, tx: rusqlite::Transaction<'_>) -> Result<()> {
        db(tx.commit())?;
        self.signal_event_wake();
        Ok(())
    }

    fn coordination_connection(&self) -> Result<MutexGuard<'_, Connection>> {
        let process = self.process_identity()?;
        let conn = self
            .inner
            .conn
            .lock()
            .map_err(|_| Error::Storage("store lock poisoned; restart and inspect"))?;
        if let Some(process) = process.as_ref() {
            coordination::validate_process(&conn, process)?;
        }
        Ok(conn)
    }

    pub(crate) fn connection(&self) -> Result<StoreConnectionGuard<'_>> {
        let process = self.process_identity()?;
        let mut conn = self.coordination_connection()?;
        coordination::validate_ordinary_access(&conn)?;
        let access_lease = if let Some(process) = process.as_ref() {
            Some(coordination::acquire_scope_lease(
                &mut conn,
                process,
                LocalLeaseKind::Write,
                coordination::ORDINARY_ACCESS_SCOPE,
                None,
                Duration::from_secs(30 * 60),
            )?)
        } else {
            None
        };
        Ok(StoreConnectionGuard {
            conn,
            process,
            access_lease,
        })
    }
    fn coordinated_process(&self) -> Result<coordination::ProcessIdentity> {
        self.process_identity()?.ok_or(Error::Denied(
            "local coordination requires a persistent store process",
        ))
    }

    pub fn local_process_info(&self) -> Result<LocalProcessInfo> {
        let process = self.coordinated_process()?;
        let c = self.coordination_connection()?;
        coordination::process_info(&c, &process)
    }

    pub fn heartbeat_local_process(&self) -> Result<LocalProcessInfo> {
        let process = self.coordinated_process()?;
        let c = self.coordination_connection()?;
        coordination::heartbeat_process(&c, &process)
    }

    pub fn acquire_local_write_lease(
        &self,
        scope_key: &str,
        ttl: Duration,
    ) -> Result<LocalCoordinationLease> {
        let process = self.coordinated_process()?;
        let mut c = self.coordination_connection()?;
        coordination::acquire_scope_lease(
            &mut c,
            &process,
            LocalLeaseKind::Write,
            scope_key,
            None,
            ttl,
        )
    }

    pub fn acquire_local_execution_lease(
        &self,
        scope_key: &str,
        run_id: Option<&str>,
        ttl: Duration,
    ) -> Result<LocalCoordinationLease> {
        let process = self.coordinated_process()?;
        let mut c = self.coordination_connection()?;
        coordination::acquire_scope_lease(
            &mut c,
            &process,
            LocalLeaseKind::Execution,
            scope_key,
            run_id,
            ttl,
        )
    }

    pub fn settle_local_lease(
        &self,
        lease: &LocalCoordinationLease,
        uncertain_external_effect: bool,
    ) -> Result<()> {
        if uncertain_external_effect && lease.kind != LocalLeaseKind::Execution {
            return Err(Error::Config(
                "only execution leases can preserve an unknown external-effect hazard".into(),
            ));
        }
        let process = self.coordinated_process()?;
        let mut c = self.coordination_connection()?;
        coordination::settle_scope_lease(&mut c, &process, lease, uncertain_external_effect)
    }

    pub fn resolve_local_execution_hazard(
        &self,
        scope_key: &str,
        expected_generation: u64,
        note: &str,
    ) -> Result<()> {
        let process = self.coordinated_process()?;
        let mut c = self.coordination_connection()?;
        coordination::resolve_execution_hazard(
            &mut c,
            &process,
            scope_key,
            expected_generation,
            note,
        )
    }

    pub fn acquire_local_maintenance_lease(
        &self,
        purpose: &str,
        ttl: Duration,
    ) -> Result<LocalMaintenanceLease> {
        let process = self.coordinated_process()?;
        let mut fence = self.inner.vault_maintenance.lock().map_err(|_| {
            Error::Storage("owner vault maintenance fence poisoned; restart and inspect")
        })?;
        if fence.is_some() {
            return Err(Error::Conflict(
                "original owner already holds a vault maintenance fence",
            ));
        }
        // Acquire the actual ORIGINAL file-vault gate BEFORE admitting the
        // SQLite maintenance lease. try_lock_exclusive is deliberately
        // nonblocking: an in-flight SecretStore put/delete holds a shared lock
        // until its actual write/sync is closed, so a hot/cross-resource
        // capture must fail rather than race the ciphertext files. Fresh and
        // cached direct vault handles alike must take that same stable inode.
        let vault_file = if let Some(root) = self.directory() {
            let file = secret_store::open_vault_mutation_file(root)?;
            FileExt::try_lock_exclusive(&file).map_err(|_| {
                Error::Conflict(
                    "SecretStore mutation in progress or another owner vault fence active",
                )
            })?;
            Some(file)
        } else {
            None
        };
        let mut c = self.coordination_connection()?;
        let lease = coordination::acquire_maintenance(&mut c, &process, purpose, ttl)?;
        if let Some(file) = vault_file {
            *fence = Some((lease.clone(), file));
        }
        Ok(lease)
    }

    pub fn release_local_maintenance_lease(&self, lease: &LocalMaintenanceLease) -> Result<()> {
        let mut fence = self.inner.vault_maintenance.lock().map_err(|_| {
            Error::Storage("owner vault maintenance fence poisoned; restart and inspect")
        })?;
        if self.directory().is_some()
            && !fence.as_ref().is_some_and(|(current, _)| current == lease)
        {
            return Err(Error::Denied(
                "original vault maintenance lease identity changed",
            ));
        }
        let process = self.coordinated_process()?;
        let mut c = self
            .inner
            .conn
            .lock()
            .map_err(|_| Error::Storage("store lock poisoned; restart and inspect"))?;
        coordination::release_maintenance(&mut c, &process, lease)?;
        // SQL maintenance release is committed BEFORE the OS vault lock is
        // dropped; there is no window where private blobs can change while
        // the old SQL writer still claims a quiesced composite capture.
        fence.take();
        Ok(())
    }

    pub fn create(
        &self,
        owner: &PrincipalId,
        title: &str,
        binding: SessionBinding,
    ) -> Result<(SessionInfo, BranchInfo)> {
        label(title, 160)?;
        validate_binding(&binding)?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = ensure_user_for_principal(&tx, owner)?;
        let realm: String = db(tx.query_row(
            "SELECT realm_id FROM users WHERE user_id=?1",
            [&user],
            |r| r.get(0),
        ))?;
        let (_, workspace) = resources::ensure_default_domain_workspace(&tx, &user, &realm)?;
        let result =
            resources::create_in_workspace_tx(&tx, owner, title, &binding, &workspace, None)?;
        db(tx.commit())?;
        Ok(result)
    }
    pub fn session(&self, actor: &PrincipalId, session: &str) -> Result<SessionInfo> {
        let c = self.connection()?;
        context::authorized_session_record(&c, session, actor)?.into_info(&c, session)
    }

    /// Session-authorized run lookup. Accepts either a branch ID or name.
    pub fn active_turn_for_branch(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<Option<u64>> {
        let c = self.connection()?;
        context::authorize_tree(&c, session, actor)?;
        let branch = branch_in(&c, session, branch)?;
        turn_observation::running_turn_in(&c, session, &branch.id, branch.active_run.as_deref())
    }

    pub fn authorize_agent_permission(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
        permission: AgentPermission,
    ) -> Result<AgentAccessEvidence> {
        let c = self.connection()?;
        let branch = branch_in(&c, session, branch)?;
        agent_owner::authorize_permission(
            &c,
            actor,
            agent_owner::AgentKey::new(session, &branch.id),
            permission,
        )
    }

    pub fn authorize_agent_access(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
        action: SessionParticipationAction,
    ) -> Result<AgentAccessEvidence> {
        let c = self.connection()?;
        let branch = branch_in(&c, session, branch)?;
        agent_owner::authorize_access(
            &c,
            actor,
            agent_owner::AgentKey::new(session, &branch.id),
            action,
        )
    }

    pub fn authorize_agent_access_ref(
        &self,
        actor: &PrincipalId,
        canonical_ref: &str,
        action: SessionParticipationAction,
    ) -> Result<AgentAccessEvidence> {
        let c = self.connection()?;
        let (session, branch) = agent_owner::key_for_ref(&c, canonical_ref)?;
        agent_owner::authorize_access(
            &c,
            actor,
            agent_owner::AgentKey::new(&session, &branch),
            action,
        )
    }

    pub fn agent_access_list(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<AgentAccessSnapshot> {
        self.read_agent_snapshot(|tx| {
            let branch = branch_in(tx, session, branch)?;
            agent_owner::access_snapshot(tx, actor, agent_owner::AgentKey::new(session, &branch.id))
        })
    }

    pub fn agent_access_set(
        &self,
        requestor: &PrincipalId,
        session: &str,
        branch: &str,
        principal_ref: &str,
        permissions: Option<AgentPermissions>,
        expected_rev: u64,
    ) -> Result<u64> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let branch = branch_in(&tx, session, branch)?;
        let next = Self::agent_access_set_in(
            &tx,
            requestor,
            agent_owner::AgentKey::new(session, &branch.id),
            principal_ref,
            permissions,
            expected_rev,
            principal_groups::PrincipalLookup::RegisterKnownUser,
        )?;
        self.commit_and_wake(tx)?;
        Ok(next)
    }

    fn agent_access_set_in(
        connection: &Connection,
        requestor: &PrincipalId,
        agent: agent_owner::AgentKey<'_>,
        principal_ref: &str,
        permissions: Option<AgentPermissions>,
        expected_rev: u64,
        lookup: principal_groups::PrincipalLookup,
    ) -> Result<u64> {
        let permissions = permissions.unwrap_or_default().validate()?;
        agent_owner::authorize_permission(connection, requestor, agent, AgentPermission::Manage)?;
        workspace_writer::require_workspace_writer_for_session(connection, agent.session)?;
        if agent_owner::revision(connection, agent)? != expected_rev {
            return Err(Error::Conflict("stale Agent revision"));
        }
        let (domain, owner_kind, owner_handle): (String, String, String) = db(connection
            .query_row(
                "SELECT domain_handle,owner_kind,owner_handle FROM agent_state_current
             WHERE session_id=?1 AND branch_id=?2",
                params![agent.session, agent.branch],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            ))?;
        let (principal_kind, principal_handle) =
            principal_groups::resolve_principal_ref(connection, &domain, principal_ref, lookup)?;
        if principal_kind == owner_kind && principal_handle == owner_handle {
            return Err(Error::Denied("Agent owner access is implicit"));
        }
        let (before, _) =
            agent_owner::acl_permissions(connection, agent, &principal_kind, &principal_handle)?;
        if !before.view && permissions.view {
            history_owner::prepare_disclosure_expansion(
                connection,
                requestor,
                agent,
                &principal_kind,
                &principal_handle,
            )?;
        }
        let manager = user_for_principal(connection, requestor)?
            .ok_or(Error::Denied("Agent manager identity is inactive"))?;
        let (next, grant_rev, changed) = agent_owner::set_acl(
            connection,
            agent,
            &principal_kind,
            &principal_handle,
            permissions,
            &manager,
            expected_rev,
        )?;
        if changed {
            audit(
                connection,
                agent.session,
                requestor,
                "agent.access.changed",
                serde_json::json!({
                    "branch_id":agent.branch,
                    "principal":principal_ref,
                    "principal_kind":principal_kind,
                    "permissions":permissions,
                    "grant_rev":grant_rev,
                    "rev":next,
                }),
            )?;
            agent.emit_change(connection, requestor, agent_owner::Change::Access)?;
        }
        Ok(next)
    }

    pub fn agent_public_revision(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<u64> {
        let c = self.connection()?;
        let branch = branch_in(&c, session, branch)?;
        let agent = agent_owner::AgentKey::new(session, &branch.id);
        agent_owner::authorize_access(&c, actor, agent, SessionParticipationAction::View)?;
        agent_owner::revision(&c, agent)
    }

    pub fn agent_lifecycle(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<(String, String)> {
        let c = self.connection()?;
        let branch = branch_in(&c, session, branch)?;
        let agent = agent_owner::AgentKey::new(session, &branch.id);
        agent_owner::authorize_access(&c, actor, agent, SessionParticipationAction::View)?;
        agent_owner::lifecycle(&c, agent)
    }

    /// Compatibility adapter for the five legacy collaboration permissions.
    /// Canonical ACL mutation/disclosure semantics live in `agent_access_set`.
    pub fn set_agent_collaboration_access(
        &self,
        requestor: &PrincipalId,
        session: &str,
        branch: &str,
        participant: &PrincipalId,
        permissions: SessionParticipationPermissions,
        expected_rev: u64,
    ) -> Result<u64> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let branch = branch_in(&tx, session, branch)?;
        let next = Self::set_agent_collaboration_access_in(
            &tx,
            requestor,
            agent_owner::AgentKey::new(session, &branch.id),
            participant,
            permissions,
            expected_rev,
        )?;
        self.commit_and_wake(tx)?;
        Ok(next)
    }

    fn set_agent_collaboration_access_in(
        tx: &rusqlite::Transaction<'_>,
        requestor: &PrincipalId,
        agent: agent_owner::AgentKey<'_>,
        participant: &PrincipalId,
        permissions: SessionParticipationPermissions,
        expected_rev: u64,
    ) -> Result<u64> {
        let permissions = permissions.validate()?;
        let user = ensure_user_for_principal(tx, participant)?;
        principal_groups::ensure_user_principal_for_agent(tx, agent.session, agent.branch, &user)?;
        let domain: String = db(tx.query_row(
            "SELECT domain_handle FROM agent_state_current WHERE session_id=?1 AND branch_id=?2",
            params![agent.session, agent.branch],
            |row| row.get(0),
        ))?;
        Self::agent_access_set_in(
            tx,
            requestor,
            agent,
            &format!("/d:{domain}/i:{user}"),
            Some(permissions.into()),
            expected_rev,
            principal_groups::PrincipalLookup::Existing,
        )
    }
    pub fn set_agent_title(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
        expected_rev: u64,
        title: &str,
    ) -> Result<u64> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let branch = branch_in(&tx, session, branch)?;
        let next = Self::set_agent_title_in(
            &tx,
            actor,
            agent_owner::AgentKey::new(session, &branch.id),
            expected_rev,
            title,
        )?;
        self.commit_and_wake(tx)?;
        Ok(next)
    }

    fn require_title_editor_in(
        connection: &Connection,
        actor: &PrincipalId,
        agent: agent_owner::AgentKey<'_>,
    ) -> Result<WorkspaceWriterInfo> {
        agent_owner::authorize_permission(connection, actor, agent, AgentPermission::Manage)?;
        workspace_writer::require_workspace_writer_for_session(connection, agent.session)
    }

    fn set_agent_title_in(
        connection: &Connection,
        actor: &PrincipalId,
        agent: agent_owner::AgentKey<'_>,
        expected_rev: u64,
        title: &str,
    ) -> Result<u64> {
        label(title, 160)?;
        Self::require_title_editor_in(connection, actor, agent)?;
        let next = agent_owner::set_title(connection, agent, expected_rev, title)?;
        audit(
            connection,
            agent.session,
            actor,
            "agent.title.changed",
            serde_json::json!({"branch_id":agent.branch,"rev":next}),
        )?;
        agent.emit_change(connection, actor, agent_owner::Change::Title)?;
        Ok(next)
    }
    /// Legacy Session-scoped title compatibility state. Several public Agents
    /// may share one backing Session, so this must not be treated as an exact
    /// Agent mutation. Use `agent_edit` for the selected Agent instead.
    pub fn set_title(
        &self,
        actor: &PrincipalId,
        session: &str,
        title: &str,
    ) -> Result<SessionInfo> {
        label(title, 160)?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if !principal_is_session_owner(&tx, session, actor)? {
            return Err(Error::Denied("only session owner can change the title"));
        }
        let at = now();
        let changed = db(tx.execute(
            "UPDATE sessions SET title=?1,updated_at=?2 WHERE id=?3",
            params![title, at, session],
        ))?;
        if changed != 1 {
            return Err(Error::Denied("session unavailable or not permitted"));
        }
        audit(
            &tx,
            session,
            actor,
            "session.title_changed",
            serde_json::json!({"title": title}),
        )?;
        let info = session_in(&tx, session)?;
        db(tx.commit())?;
        Ok(info)
    }
    /// Per-user Sessions-list archive state. This is local application
    /// presentation state, not Session lifecycle or security-audit authority.
    /// Events are explicitly marked local-only so the semantic-sync cursor may
    /// advance across them without ever disclosing them to a peer.
    pub fn set_session_archived(
        &self,
        actor: &PrincipalId,
        session: &str,
        archived: bool,
    ) -> Result<()> {
        self.set_sessions_archived(actor, &[session.to_owned()], archived)
    }

    /// Atomically archive/restore a bounded visible Session selection for one
    /// viewer. All authorization and legacy-state reads happen before any new
    /// preference event is committed, so one user action cannot partially
    /// apply across its selected Sessions.
    pub fn set_sessions_archived(
        &self,
        actor: &PrincipalId,
        sessions: &[String],
        archived: bool,
    ) -> Result<()> {
        if sessions.is_empty() {
            return Ok(());
        }
        if sessions.len() > 128 {
            return Err(Error::Limit("at most 128 Sessions may be updated at once"));
        }
        let unique = sessions.iter().map(String::as_str).collect::<BTreeSet<_>>();
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let viewer = user_for_principal(&tx, actor)?
            .unwrap_or_else(|| format!("principal:{}", actor.as_str()));

        let mut changed = Vec::new();
        for session in unique {
            context::authorize_tree(&tx, session, actor)?;
            let current = session_archived_in(&tx, actor, session, &viewer)?;
            if current != archived {
                changed.push(session.to_owned());
            }
        }

        if changed.is_empty() {
            db(tx.commit())?;
            return Ok(());
        }
        let txid = durability::tx_id()?;
        for session in changed {
            durability::commit_event(
                &tx,
                &txid,
                "session.view.changed",
                "session",
                &session,
                Some(actor),
                serde_json::json!({
                    "viewer": viewer,
                    "archived": archived,
                    "sync_scope": "local"
                }),
            )?;
        }
        db(tx.commit())?;
        Ok(())
    }

    fn list_by_archive_state(
        &self,
        actor: &PrincipalId,
        archived: bool,
    ) -> Result<Vec<SessionInfo>> {
        let c = self.connection()?;
        let actor_user = user_for_principal(&c, actor)?;
        let viewer = actor_user
            .clone()
            .unwrap_or_else(|| format!("principal:{}", actor.as_str()));
        let mut q=db(c.prepare("SELECT DISTINCT s.id FROM sessions s LEFT JOIN members m ON m.session_id=s.id WHERE ((s.owner_user_id IS NULL AND s.owner=?1) OR (m.principal_user_id IS NULL AND m.principal=?1) OR (?2 IS NOT NULL AND (s.owner_user_id=?2 OR m.principal_user_id=?2 OR EXISTS(SELECT 1 FROM session_participation_grants p WHERE p.session_id=s.id AND p.user_id=?2 AND p.status='active' AND p.can_view=1)))) AND COALESCE((SELECT CAST(json_extract(c.payload_json,'$.archived') AS INTEGER) FROM commit_log c WHERE c.kind='session.view.changed' AND c.entity_type='session' AND c.entity_id=s.id AND json_extract(c.payload_json,'$.viewer')=?3 ORDER BY c.seq DESC LIMIT 1),CASE WHEN ((s.owner_user_id IS NULL AND s.owner=?1) OR (?2 IS NOT NULL AND s.owner_user_id=?2)) THEN COALESCE((SELECT CASE a.action WHEN 'session.hidden' THEN 1 ELSE 0 END FROM audit a WHERE a.session_id=s.id AND a.action IN ('session.hidden','session.restored') ORDER BY a.seq DESC LIMIT 1),0) ELSE 0 END)=?4 ORDER BY s.updated_at DESC,s.id LIMIT 200"))?;
        let rows = db(q.query_map(
            params![actor.as_str(), actor_user, viewer, i64::from(archived)],
            |r| r.get::<_, String>(0),
        ))?;
        let ids = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
        let mut visible = Vec::with_capacity(ids.len());
        for id in ids {
            match context::authorized_session_record(&c, &id, actor) {
                Ok(record) => visible.push(record.into_info(&c, &id)?),
                Err(Error::Denied(_)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(visible)
    }

    pub fn list(&self, actor: &PrincipalId) -> Result<Vec<SessionInfo>> {
        self.list_by_archive_state(actor, false)
    }

    pub fn list_archived(&self, actor: &PrincipalId) -> Result<Vec<SessionInfo>> {
        self.list_by_archive_state(actor, true)
    }
    pub fn branches(&self, actor: &PrincipalId, session: &str) -> Result<Vec<BranchInfo>> {
        let c = self.connection()?;
        context::authorize_tree(&c, session, actor)?;
        let mut q =
            db(c.prepare("SELECT id FROM branches WHERE session_id=?1 ORDER BY created_at,id"))?;
        let ids = db(db(q.query_map([session], |r| r.get::<_, String>(0)))?
            .collect::<rusqlite::Result<Vec<_>>>())?;
        ids.iter().map(|id| branch_in(&c, session, id)).collect()
    }
    /// Library grouping only. A schedule labels its own new conversation,
    /// never an existing one it later targets or notifies.
    pub fn session_is_autonomous(&self, actor: &PrincipalId, session: &str) -> Result<bool> {
        let c = self.connection()?;
        context::authorize_tree(&c, session, actor)?;
        #[cfg(feature = "pipelines")]
        if schedules::started_session(&c, actor, session)? {
            return Ok(true);
        }
        db(c.query_row(
            "SELECT EXISTS(SELECT 1 FROM llm_operations WHERE session_id=?1 AND kind='autonomous')",
            [session],
            |r| r.get(0),
        ))
    }

    pub fn branch_navigation(
        &self,
        actor: &PrincipalId,
        session: &str,
    ) -> Result<Vec<BranchNavigationInfo>> {
        let c = self.connection()?;
        context::authorize_tree(&c, session, actor)?;
        let mut query = db(c.prepare(
            "SELECT id,name,head,created_at FROM branches WHERE session_id=?1 ORDER BY created_at,id",
        ))?;
        let branch_rows = db(query.query_map([session], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        }))?;
        let branches = db(branch_rows.collect::<rusqlite::Result<Vec<_>>>())?;

        let mut node_query = db(c.prepare("SELECT id,parent_id FROM nodes WHERE session_id=?1"))?;
        let node_rows = db(node_query.query_map([session], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        }))?;
        let parents = db(node_rows.collect::<rusqlite::Result<Vec<_>>>())?
            .into_iter()
            .collect::<BTreeMap<_, _>>();

        let mut creation_heads = BTreeMap::<String, String>::new();
        let mut event_query = db(c.prepare(
            "SELECT branch_id,old_head FROM branch_ref_events WHERE cause_type='branch_created' AND branch_id IN (SELECT id FROM branches WHERE session_id=?1) ORDER BY committed_at,event_id",
        ))?;
        let events = db(event_query.query_map([session], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }))?;
        for event in events {
            let (branch, head) = db(event)?;
            creation_heads.entry(branch).or_insert(head);
        }

        let ancestry = |head: &str| {
            let mut out = BTreeSet::new();
            let mut cursor = Some(head.to_owned());
            while let Some(node) = cursor {
                if !out.insert(node.clone()) {
                    break;
                }
                cursor = parents.get(&node).cloned().flatten();
            }
            out
        };
        let current_ancestry = branches
            .iter()
            .map(|(id, _, head, _)| (id.clone(), ancestry(head)))
            .collect::<BTreeMap<_, _>>();

        let mut out = Vec::with_capacity(branches.len());
        for (id, name, head, created_at) in &branches {
            let fork_head = creation_heads.get(id).unwrap_or(head);
            let parent = branches
                .iter()
                .filter(|(candidate_id, _, _, candidate_created)| {
                    candidate_id != id && candidate_created <= created_at
                })
                .filter(|(candidate_id, _, _, _)| {
                    current_ancestry
                        .get(candidate_id)
                        .is_some_and(|nodes| nodes.contains(fork_head))
                })
                .max_by_key(|(_, _, _, candidate_created)| *candidate_created)
                .map(|(_, parent_name, _, _)| parent_name.clone());
            out.push(BranchNavigationInfo {
                id: id.clone(),
                name: name.clone(),
                parent_name: parent,
            });
        }
        Ok(out)
    }

    pub fn tree(&self, actor: &PrincipalId, session: &str) -> Result<Vec<Node>> {
        let mut connection = self.connection()?;
        let c = db(connection.transaction_with_behavior(TransactionBehavior::Deferred))?;
        context::authorize_tree(&c, session, actor)?;
        nodes_in(&c, session)
    }
    /// Read one exact durable branch under the current read policy. The owned
    /// projection carries no journal/cursor and never activates an Agent.
    pub fn read_branch_view(
        &self,
        actor: &PrincipalId,
        session_id: &str,
        branch_id: &str,
    ) -> Result<SessionView> {
        let mut connection = self.connection()?;
        let c = db(connection.transaction_with_behavior(TransactionBehavior::Deferred))?;
        read_branch_view_in(&c, actor, session_id, branch_id, true)
    }

    /// Inspect a local Agent's retained ancestry without acquiring a journal
    /// or requiring execution admission. Resolve the public ref, Agent View,
    /// and backing history disclosure in one read snapshot.
    pub fn inspect_local_agent_history(
        &self,
        actor: &PrincipalId,
        agent_ref: &str,
    ) -> Result<(String, HistoryState)> {
        self.read_agent_snapshot(|tx| {
            let (session, branch, _) = agent_owner::view_for_ref(tx, actor, agent_ref)?;
            if !matches!(
                resources::session_target_in(tx, &session)?,
                SessionExecutionTarget::Local { .. }
            ) {
                return Err(Error::Denied("remote Agent ancestry is unavailable"));
            }
            let view = read_branch_view_in(tx, actor, &session, &branch, true)?;
            let title = agent_owner::title(tx, agent_owner::AgentKey::new(&session, &branch))?;
            Ok((title, view.history))
        })
    }

    /// Exact Agent snapshot read after the v38 access cutover. Agent ACL owns
    /// disclosure; Session membership remains only a backing Session API rule.
    pub fn read_agent_branch_view(
        &self,
        actor: &PrincipalId,
        session_id: &str,
        branch_id: &str,
    ) -> Result<SessionView> {
        self.read_agent_view_with(actor, session_id, branch_id, history_in)
    }

    fn read_agent_view_with(
        &self,
        actor: &PrincipalId,
        session_id: &str,
        branch_id: &str,
        project: impl FnOnce(&Connection, &SessionInfo, &BranchInfo) -> Result<HistoryState>,
    ) -> Result<SessionView> {
        let mut connection = self.connection()?;
        let c = db(connection.transaction_with_behavior(TransactionBehavior::Deferred))?;
        let branch = idle_agent_branch_in(&c, actor, session_id, branch_id)?;
        project_agent_view_in(&c, session_id, branch, project)
    }

    /// The idle branch's reconciliation flag, without reading conversation history.
    /// This observation is not admission, hazard settlement or history validation.
    pub fn idle_agent_needs_reconciliation(
        &self,
        actor: &PrincipalId,
        session_id: &str,
        branch_id: &str,
    ) -> Result<bool> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        idle_agent_branch_in(&tx, actor, session_id, branch_id)?;
        context::needs_reconciliation_in(&tx, &session_in(&tx, session_id)?)
    }

    pub fn activate(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<(SessionView, SessionHandle)> {
        self.activate_in(actor, session, branch, None, None)
    }

    /// Recheck stock startup under the pinned writer without acquiring a
    /// journal handle or attaching a runtime. Return only the saved binding.
    pub fn local_agent_startup_binding(
        &self,
        actor: &PrincipalId,
        startup: &LocalAgentStartup,
    ) -> Result<SessionBinding> {
        let binding = startup.binding();
        self.read_agent_snapshot(|c| {
            let view = read_startup_view_in(
                c,
                actor,
                binding.session_id(),
                binding.branch_id(),
                None,
                Some(startup),
            )?;
            Ok(view.session.binding)
        })
    }

    /// Activate the exact branch under the original local writer. Source-
    /// backed Agents still require their independently approved execution.
    pub fn activate_local_agent(
        &self,
        actor: &PrincipalId,
        startup: &LocalAgentStartup,
    ) -> Result<(SessionView, SessionHandle)> {
        let binding = startup.binding();
        self.activate_in(
            actor,
            binding.session_id(),
            binding.branch_id(),
            None,
            Some(startup),
        )
    }

    /// Explicit exact native owner activation. Source-unaware callers
    /// retain the original fail-closed layout gate.
    pub fn activate_with_source(
        &self,
        source: &SandboxExecution,
    ) -> Result<(SessionView, SessionHandle)> {
        self.activate_in(
            source.actor(),
            source.agent().session_id(),
            source.agent().branch_id(),
            Some(source),
            None,
        )
    }

    fn activate_in(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
        source: Option<&SandboxExecution>,
        startup: Option<&LocalAgentStartup>,
    ) -> Result<(SessionView, SessionHandle)> {
        let guard = sandbox_owner::execution::read(source, self)?;
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let view = read_startup_view_in(&tx, actor, session, branch, guard.as_ref(), startup)?;
        db(tx.commit())?;
        let handle = SessionHandle::new(
            self.clone(),
            actor.clone(),
            view.session.id.clone(),
            view.branch.clone(),
            c.process.as_ref(),
        )
        .with_source_execution(source.cloned());
        Ok((view, handle))
    }
    pub fn fork(
        &self,
        actor: &PrincipalId,
        session: &str,
        name: &str,
        at: &str,
    ) -> Result<BranchInfo> {
        label(name, 80)?;
        if name.starts_with("b_") {
            return Err(Error::Config(
                "branch names beginning b_ are reserved for IDs".into(),
            ));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, session, actor, true)?;
        let _writer = workspace_writer::require_workspace_writer_for_session(&tx, session)?;
        context::authorize_node(&tx, session, at, actor)?;
        let kind: Option<String> = db(tx
            .query_row(
                "SELECT kind FROM nodes WHERE session_id=?1 AND id=?2",
                params![session, at],
                |r| r.get(0),
            )
            .optional())?;
        if matches!(kind.as_deref(), None | Some("prompt")) {
            return Err(Error::Conflict(
                "fork requires a root, finished attempt or checkpoint node",
            ));
        }
        let branches: i64 = db(tx.query_row(
            "SELECT count(*) FROM branches WHERE session_id=?1",
            [session],
            |r| r.get(0),
        ))?;
        if branches >= 1024 {
            return Err(Error::Limit("session branch limit reached"));
        }
        let branch = id("b")?;
        db(tx.execute(
            "INSERT INTO branches(id,session_id,name,head,created_at) VALUES(?1,?2,?3,?4,?5)",
            params![branch, session, name, at, now()],
        ))?;
        let txid = durability::tx_id()?;
        let created = branch_in(&tx, session, &branch)?;
        durability::ref_event(
            &tx,
            &BranchInfo {
                id: created.id.clone(),
                session_id: created.session_id.clone(),
                name: created.name.clone(),
                head: at.into(),
                revision: 0,
                active_run: None,
            },
            at,
            0,
            actor,
            "branch_created",
            None,
            &txid,
        )?;
        audit(
            &tx,
            session,
            actor,
            "branch.fork",
            serde_json::json!({"branch":branch,"at":at}),
        )?;
        job_exposure::publish_agent_branch_created(
            &tx,
            &txid,
            Some(actor),
            session,
            &branch,
            at,
            name,
        )?;
        agent_owner::created(&tx, agent_owner::AgentKey::new(session, &branch), None)?;
        let out = branch_in(&tx, session, &branch)?;
        db(tx.commit())?;
        Ok(out)
    }
    /// Explicit human-authored summary: keeps all original nodes, cuts only the
    /// future context projection. No paid LLM summarization or hidden truncation.
    pub fn checkpoint(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
        expected: u64,
        summary: &str,
    ) -> Result<BranchInfo> {
        if summary.trim().is_empty() || summary.len() > aw_agent_core::limits::MAX_PROMPT_BYTES {
            return Err(Error::Limit("checkpoint needs 1..131072 UTF-8 bytes"));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, session, actor, true)?;
        let _writer = workspace_writer::require_workspace_writer_for_session(&tx, session)?;
        let b = branch_in(&tx, session, branch)?;
        context::authorize_node(&tx, session, &b.head, actor)?;
        if b.revision != expected || b.active_run.is_some() {
            return Err(Error::Conflict("branch moved or is busy"));
        }
        let count: i64 = db(tx.query_row(
            "SELECT count(*) FROM nodes WHERE session_id=?1",
            [session],
            |r| r.get(0),
        ))?;
        if count >= MAX_SESSION_NODES as i64 {
            return Err(Error::Limit(
                "session node limit reached; export and start another session",
            ));
        }
        let node = id("n")?;
        insert_node(
            &tx,
            session,
            &node,
            Some(&b.head),
            "checkpoint",
            actor,
            serde_json::json!({"summary":summary,"authored_by_user":true}),
        )?;
        let changed=db(tx.execute("UPDATE branches SET head=?1,revision=revision+1 WHERE id=?2 AND head=?3 AND revision=?4 AND active_run IS NULL",params![node,b.id,b.head,b.revision]))?;
        if changed != 1 {
            return Err(Error::Conflict("branch moved during checkpoint; reload"));
        }
        let txid = durability::tx_id()?;
        durability::ref_event(
            &tx,
            &b,
            &node,
            b.revision + 1,
            actor,
            "checkpoint",
            Some(&node),
            &txid,
        )?;
        db(tx.execute(
            "UPDATE sessions SET updated_at=?1 WHERE id=?2",
            params![now(), session],
        ))?;
        audit(
            &tx,
            session,
            actor,
            "context.checkpoint",
            serde_json::json!({"node":node,"previous_head":b.head}),
        )?;
        let out = branch_in(&tx, session, &b.id)?;
        let _sealed = history_owner::seal_in(&tx, session, &out.id)?;
        db(tx.commit())?;
        Ok(out)
    }
    /// Only the session owner changes membership. No provider credential grant is
    /// copied with session access. Shipped CLI/web remain one local principal.
    pub fn grant(
        &self,
        owner: &PrincipalId,
        session: &str,
        member: &PrincipalId,
        append: Option<bool>,
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let _s = session_in(&tx, session)?;
        if !principal_is_session_owner(&tx, session, owner)? {
            return Err(Error::Denied("only session owner manages membership"));
        }
        if append.is_some() {
            context::authorize_tree(&tx, session, owner)?;
            context::authorize_dependencies_for_grant(&tx, session, member)?;
        }
        match append {
            Some(a) => {
                let member_user = ensure_user_for_principal(&tx, member)?;
                db(tx.execute("INSERT INTO members(session_id,principal,can_append,principal_user_id) VALUES(?1,?2,?3,?4) ON CONFLICT(session_id,principal) DO UPDATE SET can_append=excluded.can_append,principal_user_id=excluded.principal_user_id",params![session,member.as_str(),i64::from(a),member_user]))?;
            }
            None => {
                let member_user = user_for_principal(&tx, member)?;
                db(tx.execute(
                    "DELETE FROM members WHERE session_id=?1 AND (principal=?2 OR (?3 IS NOT NULL AND principal_user_id=?3))",
                    params![session, member.as_str(), member_user],
                ))?;
                db(tx.execute(
                    "DELETE FROM context_source_grants WHERE session_id=?1 AND (principal=?2 OR (?3 IS NOT NULL AND principal_user_id=?3))",
                    params![session, member.as_str(), member_user],
                ))?;
            }
        }
        audit(
            &tx,
            session,
            owner,
            "membership.changed",
            serde_json::json!({"member":member,"append":append}),
        )?;
        let txid = durability::tx_id()?;
        durability::commit_event(
            &tx,
            &txid,
            "membership.changed",
            "session",
            session,
            Some(owner),
            serde_json::json!({"session_id":session,"member":member.as_str(),"append":append}),
        )?;
        db(tx.commit())?;
        self.signal_event_wake();
        Ok(())
    }
    pub fn usage(&self, actor: &PrincipalId, session: &str) -> Result<StoredUsage> {
        let c = self.connection()?;
        context::authorize_tree(&c, session, actor)?;
        let mut q=db(c.prepare("SELECT i.identity_json,i.metadata_json FROM invocation_receipts i JOIN runs r ON r.id=i.run_id WHERE r.session_id=?1 ORDER BY r.started_at,r.turn_id,i.ordinal"))?;
        let rows = db(q.query_map([session], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        }))?;
        let mut out = StoredUsage {
            actor: actor.clone(),
            model_calls: 0,
            input_tokens: Some(0),
            output_tokens: Some(0),
            calls_without_complete_usage: 0,
        };
        for row in rows {
            let (identity, meta) = db(row)?;
            let who: aw_agent_core::InvocationIdentity = decode(&identity)?;
            if &who.actor != actor {
                continue;
            }
            let m: Option<aw_agent_core::CompletionMeta> =
                meta.as_deref().map(decode).transpose()?;
            let input = m.as_ref().and_then(|v| v.usage.input_tokens);
            let output = m.as_ref().and_then(|v| v.usage.output_tokens);
            out.model_calls += 1;
            out.calls_without_complete_usage += u64::from(input.is_none() || output.is_none());
            out.input_tokens = out
                .input_tokens
                .zip(input)
                .and_then(|(a, b)| a.checked_add(b));
            out.output_tokens = out
                .output_tokens
                .zip(output)
                .and_then(|(a, b)| a.checked_add(b));
        }
        drop(q);
        let mut q=db(c.prepare("SELECT o.identity_json,o.metadata_json FROM context_operations o JOIN context_plans p ON p.id=o.plan_id WHERE p.target_session=?1 AND o.actor=?2 AND o.identity_json IS NOT NULL ORDER BY o.created_at,o.id"))?;
        for row in db(q.query_map(params![session, actor.as_str()], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        }))? {
            let (_, meta) = db(row)?;
            let m: Option<aw_agent_core::CompletionMeta> =
                meta.as_deref().map(decode).transpose()?;
            let input = m.as_ref().and_then(|m| m.usage.input_tokens);
            let output = m.as_ref().and_then(|m| m.usage.output_tokens);
            out.model_calls += 1;
            out.calls_without_complete_usage += u64::from(input.is_none() || output.is_none());
            out.input_tokens = out
                .input_tokens
                .zip(input)
                .and_then(|(a, b)| a.checked_add(b));
            out.output_tokens = out
                .output_tokens
                .zip(output)
                .and_then(|(a, b)| a.checked_add(b));
        }
        Ok(out)
    }
    pub fn backup(&self, destination: &Path) -> Result<()> {
        let process = self.process_identity()?;
        let maintenance = if process.is_some() {
            Some(self.acquire_local_maintenance_lease("backup", Duration::from_secs(30 * 60))?)
        } else {
            None
        };
        // AW-P6-10K: a failed exclusive create means the destination is NOT
        // ours. Never unlink a preexisting snapshot, private file or symlink
        // merely because the no-overwrite guard rejected the backup request.
        // Once this call has created its own temporary output, failures may
        // clean up that incomplete snapshot only.
        let mut created_by_this_backup = false;
        let result: Result<()> = (|| {
            let f = private_new(destination)?;
            created_by_this_backup = true;
            drop(f);
            let c = self
                .inner
                .conn
                .lock()
                .map_err(|_| Error::Storage("store lock poisoned; restart and inspect"))?;
            db(c.execute(
                "VACUUM INTO ?1",
                [destination
                    .to_str()
                    .ok_or_else(|| Error::Config("backup path must be UTF-8".into()))?],
            ))?;
            // SQLite VACUUM INTO yields a transactionally consistent image,
            // but does not promise an fsynced destination file. Keep the
            // original private-only custody and explicitly sync the file and
            // its directory before reporting a durable successful backup.
            let snapshot = aw_platform::open_private_existing(destination, false)?;
            snapshot.sync_all()?;
            aw_platform::sync_parent(destination)?;
            Ok(())
        })();
        if result.is_err() && created_by_this_backup {
            let _ = fs::remove_file(destination);
        }
        let release = if let Some(lease) = maintenance.as_ref() {
            self.release_local_maintenance_lease(lease)
        } else {
            Ok(())
        };
        result?;
        release
    }

    /// Restore a Phase-34 SQLite snapshot of this same store. owner.lock remains
    /// held for the entire operation. Restore is staged first: the staged image
    /// advances restore_generation and fences all pre-restore process/lease state
    /// before the SQLite backup API can atomically make that image live. Thus a
    /// crash during copy leaves the old database, while a crash after DONE leaves
    /// an already-fenced restored database.
    pub fn restore_backup(&self, source: &Path) -> Result<()> {
        let process = self.coordinated_process()?;
        if self.inner.mode != StoreMode::OwnerLock {
            return Err(Error::Denied(
                "database restore requires the authoritative owner/service mode",
            ));
        }
        let source_meta = fs::symlink_metadata(source)?;
        if !source_meta.is_file() || source_meta.file_type().is_symlink() {
            return Err(Error::Denied(
                "restore source must be a regular SQLite backup file",
            ));
        }
        let source = source.canonicalize()?;
        reject_cold_directory(
            source
                .parent()
                .ok_or(Error::Denied("invalid restore source"))?,
        )?;
        let source_conn = db(Connection::open_with_flags(
            source,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ))?;
        db(source_conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;"))?;
        let source_version: i64 =
            db(source_conn.pragma_query_value(None, "user_version", |r| r.get(0)))?;
        let source_app: i64 =
            db(source_conn.pragma_query_value(None, "application_id", |r| r.get(0)))?;
        if source_version != LATEST_SCHEMA_VERSION || source_app != APPLICATION_ID {
            return Err(Error::Storage(
                "restore source is not a current aw SQLite snapshot",
            ));
        }
        reject_quarantined_image(&source_conn)?;
        let source_check: String =
            db(source_conn.query_row("PRAGMA quick_check", [], |r| r.get(0)))?;
        let source_fk: i64 = db(source_conn.query_row(
            "SELECT count(*) FROM pragma_foreign_key_check",
            [],
            |r| r.get(0),
        ))?;
        if source_check != "ok" || source_fk != 0 {
            return Err(Error::Storage(
                "restore source failed SQLite integrity validation",
            ));
        }
        let source_store_id: String = db(source_conn.query_row(
            "SELECT value FROM store_meta WHERE key='store_id'",
            [],
            |r| r.get(0),
        ))?;
        let source_generation: u64 = db(source_conn.query_row(
            "SELECT value FROM store_meta WHERE key='restore_generation'",
            [],
            |r| r.get::<_, String>(0),
        ))?
        .parse()
        .map_err(|_| Error::Storage("invalid restore source generation"))?;
        let live_store_id = {
            let c = self.connection()?;
            db(c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0),
            ))?
        };
        if source_store_id != live_store_id {
            return Err(Error::Conflict(
                "restore source belongs to another store; semantic import is required instead",
            ));
        }

        let lease =
            self.acquire_local_maintenance_lease("restore", Duration::from_secs(30 * 60))?;
        let previous_live_generation = process.store_generation;
        let staged = (|| -> Result<(Connection, coordination::ProcessIdentity)> {
            let mut staged = db(Connection::open_in_memory())?;
            copy_sqlite_backup(&source_conn, &mut staged, "restore staging")?;
            reject_quarantined_image(&staged)?;
            if store_scope::StoreId::load(&staged)?.as_str() != live_store_id {
                return Err(Error::Conflict("restore staging Store identity changed"));
            }
            event_cutover::validate_audiences(&staged)?;
            let next = coordination::prepare_restore_snapshot(
                &mut staged,
                &process,
                previous_live_generation,
                source_generation,
            )?;
            // Rebind the derived Event index before publishing the new StoreScope.
            event_projection::normalize(&mut staged)?;
            source_compatibility::revalidate(&mut staged, &self.inner.source_drivers, false)?;
            let check: String = db(staged.query_row("PRAGMA quick_check", [], |r| r.get(0)))?;
            let fk: i64 = db(staged.query_row(
                "SELECT count(*) FROM pragma_foreign_key_check",
                [],
                |r| r.get(0),
            ))?;
            if check != "ok" || fk != 0 {
                return Err(Error::Storage(
                    "staged restored SQLite database failed integrity validation",
                ));
            }
            Ok((staged, next))
        })();

        let (staged, next) = match staged {
            Ok(value) => value,
            Err(error) => {
                let _ = self.release_local_maintenance_lease(&lease);
                return Err(error);
            }
        };

        let copy_result = (|| -> Result<()> {
            let mut destination = self
                .inner
                .conn
                .lock()
                .map_err(|_| Error::Storage("store lock poisoned; restart and inspect"))?;
            copy_sqlite_backup(&staged, &mut destination, "restore")?;
            Ok(())
        })();
        if let Err(error) = copy_result {
            // sqlite3_backup_finish rolls an incomplete destination copy back.
            let _ = self.release_local_maintenance_lease(&lease);
            return Err(error);
        }

        phase34_after_restore_commit_crash_hook();
        let mut slot = self.inner.process.lock().map_err(|_| {
            Error::Storage("local process identity lock poisoned; restart and inspect")
        })?;
        *slot = Some(next);
        // AW-P6-10N: the restored SQLite image already reset the old
        // maintenance lease to idle while fencing the old process generation.
        // Release only the corresponding ORIGINAL file-vault fence now that
        // the replacement authoritative Process identity is installed.
        drop(slot);
        let mut fence = self.inner.vault_maintenance.lock().map_err(|_| {
            Error::Storage("owner vault maintenance fence poisoned; restart and inspect")
        })?;
        if !fence.as_ref().is_some_and(|(current, _)| current == &lease) {
            return Err(Error::Denied(
                "restore vault fence changed during owner generation transition",
            ));
        }
        fence.take();
        drop(fence);
        self.signal_event_wake();
        Ok(())
    }

    pub fn context_info(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<ContextInfo> {
        let (view, _) = self.activate(actor, session, branch)?;
        Conversation::validate_history(&view.session.binding.system_prompt, &view.history)?;
        let completed = view
            .history
            .turns
            .iter()
            .filter(|t| t.outcome == Outcome::Completed);
        let bytes = view.session.binding.system_prompt.len()
            + view.history.summary.as_ref().map_or(0, |s| s.len() + 80)
            + view
                .history
                .context_blocks
                .iter()
                .map(aw_agent_core::ContextBlock::context_bytes)
                .sum::<usize>()
            + completed
                .map(|t| {
                    if t.context_messages.is_empty() {
                        t.prompt.len() + t.answer.len()
                    } else {
                        t.context_messages
                            .iter()
                            .map(aw_agent_core::Message::context_bytes)
                            .sum()
                    }
                })
                .sum::<usize>();
        Ok(ContextInfo {
            active_turns: view.history.turns.len(),
            completed_turns: view
                .history
                .turns
                .iter()
                .filter(|t| t.outcome == Outcome::Completed)
                .count(),
            context_bytes: bytes,
            history_bytes: aw_agent_core::limits::json_size(&view.history)
                .map_err(json_encode_error)?,
            checkpoint: view.history.summary.is_some(),
            budget_bytes: aw_agent_core::limits::MAX_CONTEXT_BYTES,
        })
    }
}

fn copy_sqlite_backup(
    from: &Connection,
    to: &mut Connection,
    operation: &'static str,
) -> Result<()> {
    use rusqlite::backup::{Backup, StepResult};
    let backup = db(Backup::new(from, to))?;
    let mut blocked_steps = 0u32;
    loop {
        match db(backup.step(256))? {
            StepResult::Done => return Ok(()),
            StepResult::More => blocked_steps = 0,
            StepResult::Busy | StepResult::Locked => {
                blocked_steps = blocked_steps.saturating_add(1);
                if blocked_steps > 100 {
                    return Err(match operation {
                        "restore" => Error::Conflict(
                            "SQLite restore stayed busy; no external effect was replayed",
                        ),
                        _ => Error::Conflict(
                            "SQLite backup copy stayed busy; no external effect was replayed",
                        ),
                    });
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                return Err(Error::Storage(
                    "unsupported SQLite backup step state during bounded copy",
                ));
            }
        }
    }
}

#[cfg(test)]
fn phase34_after_restore_commit_crash_hook() {
    let Ok(path) = std::env::var("AW_PHASE34_RESTORE_COMMIT_READY") else {
        return;
    };
    let _ = std::fs::write(path, b"restore_committed");
    std::thread::sleep(Duration::from_secs(60));
}
#[cfg(not(test))]
fn phase34_after_restore_commit_crash_hook() {}

fn initialize(c: &mut Connection) -> Result<()> {
    initialize_through(c, LATEST_SCHEMA_VERSION)
}

fn initialize_through(c: &mut Connection, target: i64) -> Result<()> {
    configure_connection(c)?;
    let version: i64 = db(c.pragma_query_value(None, "user_version", |r| r.get(0)))?;
    let app: i64 = db(c.pragma_query_value(None, "application_id", |r| r.get(0)))?;
    if version == 0 {
        let count: i64 = db(c.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
            [],
            |r| r.get(0),
        ))?;
        if count != 0 || app != 0 {
            return Err(Error::Storage(
                "not an empty aw database; refusing migration",
            ));
        }
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        db(tx.execute_batch(SCHEMA))?;
        db(tx.pragma_update(None, "application_id", APPLICATION_ID))?;
        db(tx.commit())?;
    } else if !matches!(version, 1..=LATEST_SCHEMA_VERSION) || app != APPLICATION_ID {
        return Err(Error::Storage(
            "unsupported schema/application ID; preserve database and upgrade explicitly",
        ));
    }
    let mut current = version.max(1);
    while current < target {
        match current {
            1 => migrate_context(c)?,
            2 => migrate_durable_runtime(c)?,
            3 => migrate_domains_workspaces(c)?,
            4 => migrate_peer_remote_sessions(c)?,
            5 => migrate_fleet_operations(c)?,
            6 => migrate_federation_leases(c)?,
            7 => migrate_semantic_sync(c)?,
            8 => migrate_remote_session_execution(c)?,
            9 => migrate_semantic_materialization(c)?,
            10 => migrate_domain_authority(c)?,
            11 => migrate_domain_authority_replica(c)?,
            12 => migrate_workspace_writer(c)?,
            13 => migrate_workspace_replica(c)?,
            14 => migrate_identity_continuity(c)?,
            15 => migrate_auth_secret_store(c)?,
            16 => migrate_oidc_oauth(c)?,
            17 => migrate_materialized_context(c)?,
            18 => migrate_sqlite_coordination(c)?,
            19 => migrate_trusted_local_direct(c)?,
            20 => migrate_multiplayer_drafts(c)?,
            21 => migrate_pipelines(c)?,
            22 => migrate_coordination_shape_repair(c)?,
            23 => migrate_routing_affinity(c)?,
            24 => migrate_subagents(c)?,
            25 => migrate_subagent_execution_bindings(c)?,
            26 => migrate_delegation_budgets(c)?,
            27 => migrate_recursive_subagents(c)?,
            28 => migrate_child_routing(c)?,
            29 => migrate_team_topology(c)?,
            30 => migrate_planner_dags(c)?,
            31 => migrate_guardian_reviews(c)?,
            32 => migrate_pipeline_schedules(c)?,
            33 => migrate_shared_session_participation(c)?,
            34 => migrate_remote_view_trust(c)?,
            35 => migrate_runtime_admission_indexes(c)?,
            36 => migrate_job_exposure_repair(c)?,
            37 => db(stage_agent_owner(c)?.commit())?,
            38 => migrate_domain_principals(c)?,
            39 => migrate_history_owner(c)?,
            40 => migrate_sandbox_owner(c)?,
            41 => migrate_agent_input_plan(c)?,
            42 => migrate_agent_input_replay(c)?,
            43 => migrate_event_projection(c)?,
            44 => migrate_event_sources(c)?,
            45 => migrate_event_read_cursors(c)?,
            46 => migrate_event_read_placement(c)?,
            47 => migrate_event_subscriptions(c)?,
            48 => migrate_event_inputs(c)?,
            49 => migrate_event_disclosure_causal(c)?,
            50 => migrate_custom_events(c)?,
            51 => migrate_event_handlers(c)?,
            52 => migrate_event_universe_placement(c)?,
            53 => migrate_event_delivery_cutover(c)?,
            54 => migrate_source_schema(c, 55, "source-bindings", SOURCE_BINDING_SCHEMA)?,
            55 => migrate_source_schema(c, 56, "checkpoints", CHECKPOINT_SCHEMA)?,
            56 => {
                migrate_source_schema(c, 57, "construction-receipts", CONSTRUCTION_RECEIPT_SCHEMA)?
            }
            57 => migrate_source_schema(c, 58, "sandbox-grants", SANDBOX_GRANT_SCHEMA)?,
            58 => migrate_source_schema(c, 59, "vault-grants", VAULT_GRANT_SCHEMA)?,
            59 => migrate_source_schema(
                c,
                60,
                "project-construction-origin",
                PROJECT_CONSTRUCTION_ORIGIN_SCHEMA,
            )?,
            60 => {
                migrate_source_schema(c, 61, "held-source-boundary", HELD_SOURCE_BOUNDARY_SCHEMA)?
            }
            61 => migrate_source_schema(c, 62, "context-disclosure", CONTEXT_DISCLOSURE_SCHEMA)?,
            62 => migrate_source_schema(c, 63, "harness-candidates", HARNESS_CANDIDATE_SCHEMA)?,
            63 => migrate_source_schema(c, 64, "harness-bindings", HARNESS_BINDING_SCHEMA)?,
            64 => migrate_source_schema(
                c,
                65,
                "pipeline-harness-constraints",
                PIPELINE_HARNESS_CONSTRAINT_SCHEMA,
            )?,
            65 => migrate_source_schema(
                c,
                66,
                "routing-harness-constraints",
                ROUTING_HARNESS_CONSTRAINT_SCHEMA,
            )?,
            66 => migrate_source_schema(
                c,
                67,
                "context-harness-quiescence",
                CONTEXT_HARNESS_QUIESCENCE_SCHEMA,
            )?,
            67 => migrate_source_schema(
                c,
                68,
                "auxiliary-harness-quiescence",
                AUXILIARY_HARNESS_QUIESCENCE_SCHEMA,
            )?,
            68 => migrate_source_schema(
                c,
                69,
                "prompt-context-projections",
                PROMPT_CONTEXT_PROJECTION_SCHEMA,
            )?,
            69 => migrate_source_schema(
                c,
                70,
                "prompt-context-prefixes",
                PROMPT_CONTEXT_PREFIX_SCHEMA,
            )?,
            // Reader contract only: older binaries must not discard typed invocation evidence.
            70 => migrate_source_schema(c, 71, "tool-declaration-evidence", "")?,
            71 => migrate_source_schema_with(
                c,
                72,
                "event-read-checkpoints",
                include_str!("../migrations/072_event_read_checkpoints.sql"),
                event_read::initialize_key,
            )?,
            72 => migrate_source_schema(
                c,
                73,
                "event-one-shot-subscriptions",
                include_str!("../migrations/073_event_one_shot_subscriptions.sql"),
            )?,
            73 => migrate_source_schema(
                c,
                74,
                "durable-source-jobs",
                include_str!("../migrations/074_durable_source_jobs.sql"),
            )?,
            74 => migrate_source_schema(
                c,
                75,
                "schedule-occurrence-events",
                include_str!("../migrations/075_schedule_occurrence_events.sql"),
            )?,
            75 => migrate_source_schema_with(c, 76, "continuous-file-sources", "", |tx| {
                let migrated: bool = db(tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM pragma_table_info('durable_source_jobs') WHERE name='start_checkpoint')",
                    [], |r| r.get(0),
                ))?;
                if !migrated {
                    db(tx.execute_batch(include_str!(
                        "../migrations/076_continuous_file_sources.sql"
                    )))?;
                }
                Ok(())
            })?,
            76 => migrate_source_schema(
                c,
                77,
                "web-input-parts",
                include_str!("../migrations/077_web_input_parts.sql"),
            )?,
            77 => migrate_source_schema(
                c,
                78,
                "agent-extension-state",
                include_str!("../migrations/078_agent_extension_state.sql"),
            )?,
            78 => migrate_source_schema(
                c,
                79,
                "event-handler-metadata-placement",
                include_str!("../migrations/079_event_handler_metadata_placement.sql"),
            )?,
            79 => migrate_source_schema(
                c,
                80,
                "event-subscription-metadata-placement",
                include_str!("../migrations/080_event_subscription_metadata_placement.sql"),
            )?,
            _ => return Err(Error::Storage("missing Store migration")),
        }
        let migrated = db(c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)))?;
        if migrated != current + 1 {
            return Err(Error::Storage(
                "Store migration did not advance one version",
            ));
        }
        current = migrated;
    }
    if current >= 38 {
        job_exposure::normalize_agent_exposures(c)?;
    }
    if current >= 44 {
        event_projection::normalize(c)?;
    }
    let check: String = db(c.query_row("PRAGMA quick_check", [], |r| r.get(0)))?;
    if check != "ok" {
        return Err(Error::Storage("SQLite integrity check failed"));
    }
    Ok(())
}

fn table_has_column(c: &Connection, table: &str, column: &str) -> Result<bool> {
    let pragma = match table {
        "runs" => "pragma_table_info('runs')",
        "context_operations" => "pragma_table_info('context_operations')",
        "web_requests" => "pragma_table_info('web_requests')",
        _ => {
            return Err(Error::Config(
                "unsupported coordination repair table".into(),
            ))
        }
    };
    db(c.query_row(
        &format!("SELECT EXISTS(SELECT 1 FROM {pragma} WHERE name=?1)"),
        [column],
        |r| r.get(0),
    ))
}

fn add_coordination_column_if_missing(
    c: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<()> {
    if table_has_column(c, table, column)? {
        return Ok(());
    }
    let statement = format!("ALTER TABLE {table} ADD COLUMN {column} {definition}");
    db(c.execute_batch(&statement))?;
    Ok(())
}

fn migrate_job_exposure_repair(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='job-exposure-repair',generation=generation+1,
             target_epoch=37,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    job_exposure::repair_missing_agent_exposures(&tx)?;
    db(tx.execute_batch(JOB_EXPOSURE_REPAIR_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Job exposure repair migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn stage_agent_owner(c: &mut Connection) -> Result<rusqlite::Transaction<'_>> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='agent-owner',generation=generation+1,
             target_epoch=38,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(AGENT_OWNER_SCHEMA))?;
    let seeded = agent_owner::seed_from_legacy(&tx)?;
    let branches: usize = db(tx.query_row("SELECT count(*) FROM branches", [], |row| row.get(0)))?;
    let exposures: usize = db(tx.query_row(
        "SELECT count(*) FROM job_exposure_current
         WHERE kind='agent' AND generation='' AND state='published'",
        [],
        |row| row.get(0),
    ))?;
    let owners: usize = db(
        tx.query_row("SELECT count(*) FROM agent_state_current", [], |row| {
            row.get(0)
        }),
    )?;
    if branches != exposures || seeded != exposures || owners != exposures {
        return Err(Error::Storage(
            "Agent owner migration did not seed every exact public branch",
        ));
    }
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Agent owner migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='38' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=38,activation_epoch=38,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=38,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 38))?;
    Ok(tx)
}

fn migrate_domain_principals(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='domain-principals',generation=generation+1,
             target_epoch=39,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(DOMAIN_PRINCIPALS_SCHEMA))?;
    principal_groups::backfill_user_principals(&tx)?;
    let missing: u64 = db(tx.query_row(
        "SELECT
            (SELECT count(*) FROM domain_memberships m
             WHERE NOT EXISTS(
                 SELECT 1 FROM domain_principals p
                 WHERE p.domain_id=m.domain_id AND p.principal_handle=m.user_id
                   AND p.kind='user' AND p.user_id=m.user_id))
          + (SELECT count(*) FROM agent_state_current a
             WHERE a.owner_kind='user' AND NOT EXISTS(
                 SELECT 1 FROM domain_principals p
                 WHERE p.domain_id=a.domain_handle AND p.principal_handle=a.owner_handle
                   AND p.kind='user' AND p.user_id=a.owner_handle))
          + (SELECT count(*) FROM agent_acl_current x
             JOIN agent_state_current a
               ON a.session_id=x.session_id AND a.branch_id=x.branch_id
             WHERE x.principal_kind='user' AND NOT EXISTS(
                 SELECT 1 FROM domain_principals p
                 WHERE p.domain_id=a.domain_handle AND p.principal_handle=x.principal_handle
                   AND p.kind='user' AND p.user_id=x.principal_handle))",
        [],
        |row| row.get(0),
    ))?;
    if missing != 0 {
        return Err(Error::Storage(
            "Domain principal migration missed existing user principals",
        ));
    }
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Domain principal migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='39' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=39,activation_epoch=39,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=39,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 39))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_history_owner(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='history-owner',generation=generation+1,
             target_epoch=40,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(HISTORY_OWNER_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "History owner migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='40' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=40,activation_epoch=40,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=40,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 40))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_sandbox_owner(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='sandbox-owner',generation=generation+1,
             target_epoch=41,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(SANDBOX_OWNER_SCHEMA))?;
    let seeded = sandbox_owner::seed_existing_agents(&tx)?;
    let agents: u64 = db(
        tx.query_row("SELECT count(*) FROM agent_state_current", [], |row| {
            row.get(0)
        }),
    )?;
    let invalid: u64 = db(tx.query_row(
        "SELECT count(*)
         FROM agent_state_current a
         LEFT JOIN sandboxes_current s ON s.sandbox_id=a.sandbox_id
         WHERE a.sandbox_id IS NULL OR s.sandbox_id IS NULL
            OR s.domain_handle<>a.domain_handle
            OR s.identity_handle<>a.identity_handle
            OR s.project_handle<>a.project_handle",
        [],
        |row| row.get(0),
    ))?;
    if seeded as u64 != agents || invalid != 0 {
        return Err(Error::Storage(
            "Sandbox owner migration did not bind every authoritative Agent",
        ));
    }
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Sandbox owner migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='41' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=41,activation_epoch=41,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=41,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 41))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_agent_input_plan(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='agent-input-plan',generation=generation+1,
             target_epoch=42,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(AGENT_INPUT_PLAN_SCHEMA))?;
    let agents: u64 = db(
        tx.query_row("SELECT count(*) FROM agent_state_current", [], |row| {
            row.get(0)
        }),
    )?;
    let plans: u64 = db(
        tx.query_row("SELECT count(*) FROM agent_input_plans", [], |row| {
            row.get(0)
        }),
    )?;
    if agents != plans {
        return Err(Error::Storage(
            "Agent input-plan migration did not seed every authoritative Agent",
        ));
    }
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Agent input-plan migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='42' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=42,activation_epoch=42,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=42,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 42))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_agent_input_replay(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='agent-input-replay',generation=generation+1,
             target_epoch=43,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(AGENT_INPUT_REPLAY_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Agent input replay migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='43' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=43,activation_epoch=43,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=43,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 43))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_event_projection(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='event-projection',generation=generation+1,
             target_epoch=44,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(EVENT_PROJECTION_SCHEMA))?;
    event_projection::seed(&tx)?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Event projection migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='44' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=44,activation_epoch=44,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=44,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 44))?;
    db(tx.commit())?;
    Ok(())
}

// Additive source-owner migrations use the existing lease and epoch boundary.
fn migrate_source_schema(
    c: &mut Connection,
    target: i64,
    holder: &str,
    schema: &str,
) -> Result<()> {
    migrate_source_schema_with(c, target, holder, schema, |_| Ok(()))
}

fn migrate_source_schema_with(
    c: &mut Connection,
    target: i64,
    holder: &str,
    schema: &str,
    initialize: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<()>,
) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=?1,generation=generation+1,
             target_epoch=?2,lease_expires_at=?3,updated_at=?4
         WHERE singleton=1 AND holder_client_id IS NULL AND current_epoch=?2-1",
        params![holder, target, now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active or schema epoch changed",
        ));
    }
    db(tx.execute_batch(schema))?;
    initialize(&tx)?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "source schema migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value=?1 WHERE key='schema_epoch'",
        [target.to_string()],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=?1,activation_epoch=?1,migration_phase='ready',updated_at=?2
         WHERE singleton=1",
        params![target, now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=?1,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?2 WHERE singleton=1",
        params![target, now()],
    ))?;
    db(tx.pragma_update(None, "user_version", target))?;
    db(tx.commit())
}

fn migrate_event_delivery_cutover(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='event-delivery-cutover',generation=generation+1,
             target_epoch=54,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(EVENT_DELIVERY_CUTOVER_SCHEMA))?;
    event_cutover::cutover_all_in(&tx)?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Event delivery cutover migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='54' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=54,activation_epoch=54,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=54,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 54))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_event_universe_placement(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='event-universe-placement',generation=generation+1,
             target_epoch=53,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(EVENT_UNIVERSE_PLACEMENT_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Event universe placement migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='53' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=53,activation_epoch=53,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=53,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 53))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_event_handlers(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='event-handlers',generation=generation+1,
             target_epoch=52,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(EVENT_HANDLER_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "EventHandler migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='52' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=52,activation_epoch=52,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=52,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 52))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_custom_events(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='custom-events',generation=generation+1,
             target_epoch=51,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(CUSTOM_EVENT_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "custom Event migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='51' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=51,activation_epoch=51,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=51,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 51))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_event_disclosure_causal(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='event-disclosure-causal',generation=generation+1,
             target_epoch=50,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(EVENT_DISCLOSURE_CAUSAL_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Event disclosure/causal migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='50' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=50,activation_epoch=50,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=50,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 50))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_event_inputs(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='event-inputs',generation=generation+1,
             target_epoch=49,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(EVENT_INPUT_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "EventInput migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='49' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=49,activation_epoch=49,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=49,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 49))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_event_subscriptions(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='event-subscriptions',generation=generation+1,
             target_epoch=48,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(EVENT_SUBSCRIPTION_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Event subscription migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='48' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=48,activation_epoch=48,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=48,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 48))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_event_read_placement(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='event-read-placement',generation=generation+1,
             target_epoch=47,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(EVENT_READ_PLACEMENT_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Event read placement migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='47' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=47,activation_epoch=47,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=47,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 47))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_event_read_cursors(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='event-read-cursors',generation=generation+1,
             target_epoch=46,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(EVENT_READ_CURSOR_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Event read cursor migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='46' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=46,activation_epoch=46,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=46,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 46))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_event_sources(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='event-sources',generation=generation+1,
             target_epoch=45,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(EVENT_SOURCE_SCHEMA))?;
    event_source::seed_legacy_sources(&tx)?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |row| row.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Event source migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.execute(
        "UPDATE store_meta SET value='45' WHERE key='schema_epoch'",
        [],
    ))?;
    db(tx.execute(
        "UPDATE schema_meta
         SET schema_epoch=45,activation_epoch=45,migration_phase='ready',updated_at=?1
         WHERE singleton=1",
        [now()],
    ))?;
    db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id=NULL,generation=generation+1,current_epoch=45,target_epoch=NULL,
             lease_expires_at=NULL,updated_at=?1 WHERE singleton=1",
        [now()],
    ))?;
    db(tx.pragma_update(None, "user_version", 45))?;
    db(tx.commit())?;
    Ok(())
}

fn migrate_runtime_admission_indexes(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='runtime-admission-indexes',generation=generation+1,
             target_epoch=36,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(RUNTIME_ADMISSION_INDEX_SCHEMA))?;
    policy_admission::backfill_current(&tx)?;
    remote_start::backfill_current(&tx)?;
    job_exposure::backfill_current(&tx)?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "runtime-admission index migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_remote_view_trust(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='workspace-views-remote-view-trust',generation=generation+1,
             target_epoch=35,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(REMOTE_VIEW_TRUST_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "remote-view trust migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_shared_session_participation(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='phase5-shared-session-participation',generation=generation+1,
             target_epoch=34,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(SHARED_SESSION_PARTICIPATION_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "shared-session participation migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_pipeline_schedules(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='phase67-pipeline-schedules',generation=generation+1,
             target_epoch=33,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(PIPELINE_SCHEDULE_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "pipeline-schedule migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_guardian_reviews(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='phase50-guardian-reviews',generation=generation+1,
             target_epoch=32,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(GUARDIAN_REVIEW_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "guardian-review migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_planner_dags(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='phase49-planner-dags',generation=generation+1,
             target_epoch=31,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(PLANNER_DAGS_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "planner-dag migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_team_topology(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='phase46-team-topology',generation=generation+1,
             target_epoch=30,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(TEAM_TOPOLOGY_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "team-topology migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_child_routing(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='phase45-child-routing',generation=generation+1,
             target_epoch=29,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(CHILD_ROUTING_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "child-routing migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_recursive_subagents(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='phase44-recursive-subagents',generation=generation+1,
             target_epoch=28,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(RECURSIVE_SUBAGENT_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "recursive-subagent migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_delegation_budgets(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='phase43-delegation-budgets',generation=generation+1,
             target_epoch=27,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(DELEGATION_BUDGET_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "delegation-budget migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_subagent_execution_bindings(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='phase42-subagent-execution',generation=generation+1,
             target_epoch=26,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(SUBAGENT_EXECUTION_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "subagent-execution migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_subagents(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='phase41-subagents',generation=generation+1,
             target_epoch=25,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(SUBAGENT_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "subagent migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_routing_affinity(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='phase40-routing-affinity',generation=generation+1,
             target_epoch=24,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(ROUTING_AFFINITY_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "routing-affinity migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_coordination_shape_repair(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='post39-coordination-repair',generation=generation+1,
             target_epoch=23,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }

    for table in ["runs", "context_operations", "web_requests"] {
        add_coordination_column_if_missing(
            &tx,
            table,
            "owner_process_id",
            "TEXT REFERENCES local_process_incarnations(process_id)",
        )?;
        add_coordination_column_if_missing(
            &tx,
            table,
            "owner_store_generation",
            "INTEGER CHECK(owner_store_generation IS NULL OR owner_store_generation>0)",
        )?;
    }

    db(tx.execute_batch(COORDINATION_SHAPE_REPAIR_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "coordination-shape repair foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_pipelines(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease SET holder_client_id='phase39-owner-lock',generation=generation+1,target_epoch=22,lease_expires_at=?1,updated_at=?2 WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(PIPELINE_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "pipeline migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_multiplayer_drafts(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease SET holder_client_id='phase38-owner-lock',generation=generation+1,target_epoch=21,lease_expires_at=?1,updated_at=?2 WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(MULTIPLAYER_DRAFT_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "multiplayer-draft migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_trusted_local_direct(c: &mut Connection) -> Result<()> {
    // The migration is reached only through SessionStore::open while owner.lock
    // is held. Recovering old running rows happens after process registration;
    // direct clients never migrate a store.
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='phase35-owner-lock',generation=generation+1,
             target_epoch=20,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(TRUSTED_LOCAL_DIRECT_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "trusted-local-direct migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_sqlite_coordination(c: &mut Connection) -> Result<()> {
    // v18 still has the Phase-12 placeholder coordination tables. Production
    // reaches this point only while owner.lock is held. Refuse to reinterpret
    // any dormant prototype runtime/lease rows as safe Phase-34 authority.
    let active_legacy: i64 = db(c.query_row(
        "SELECT
           (SELECT count(*) FROM client_runtimes WHERE stopped_at IS NULL) +
           (SELECT count(*) FROM execution_leases WHERE state IN ('active','hazard'))",
        [],
        |r| r.get(0),
    ))?;
    if active_legacy != 0 {
        return Err(Error::Storage(
            "Phase-34 migration found active legacy coordination rows; preserve the database and inspect them before upgrade",
        ));
    }
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let lease_changed = db(tx.execute(
        "UPDATE migration_lease
         SET holder_client_id='phase34-owner-lock',generation=generation+1,
             target_epoch=19,lease_expires_at=?1,updated_at=?2
         WHERE singleton=1 AND holder_client_id IS NULL",
        params![now().saturating_add(60_000_000), now()],
    ))?;
    if lease_changed != 1 {
        return Err(Error::Conflict(
            "another migration lease is active; schema upgrade is excluded",
        ));
    }
    db(tx.execute_batch(SQLITE_COORDINATION_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "SQLite coordination migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_materialized_context(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(MATERIALIZED_CONTEXT_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "materialized-context migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_oidc_oauth(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(OIDC_OAUTH_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "OIDC/OAuth migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_auth_secret_store(c: &mut Connection) -> Result<()> {
    let duplicate_refresh_hash: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM auth_sessions GROUP BY refresh_token_hash HAVING count(*)>1 LIMIT 1)",
        [],
        |r| r.get(0),
    ))?;
    if duplicate_refresh_hash {
        return Err(Error::Storage(
            "auth/SecretStore migration found duplicate refresh-token hashes; preserve the database and resolve the ambiguous dormant sessions before upgrade",
        ));
    }
    let duplicate_secret_ref: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM provider_accounts WHERE credential_custody='server_secret' AND secret_ref IS NOT NULL GROUP BY secret_ref HAVING count(*)>1 LIMIT 1)",
        [],
        |r| r.get(0),
    ))?;
    if duplicate_secret_ref {
        return Err(Error::Storage(
            "auth/SecretStore migration found duplicate provider secret refs; preserve the database and resolve the ambiguous metadata before upgrade",
        ));
    }
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(AUTH_SECRET_STORE_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "auth/SecretStore migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_identity_continuity(c: &mut Connection) -> Result<()> {
    let duplicate_device_key: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM user_devices WHERE public_key IS NOT NULL AND status='active' GROUP BY public_key HAVING count(*)>1 LIMIT 1)",
        [],
        |r| r.get(0),
    ))?;
    if duplicate_device_key {
        return Err(Error::Storage(
            "identity continuity migration found duplicate active device public keys; resolve the ambiguous bindings before upgrade",
        ));
    }
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(IDENTITY_CONTINUITY_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "identity continuity migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_workspace_replica(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(WORKSPACE_REPLICA_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Workspace replica migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_workspace_writer(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(WORKSPACE_WRITER_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Workspace writer migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_domain_authority_replica(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(DOMAIN_AUTHORITY_REPLICA_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Domain authority replica migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_domain_authority(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(DOMAIN_AUTHORITY_SCHEMA))?;
    authority::backfill_domain_authority(&tx)?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Domain authority migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_semantic_materialization(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(SEMANTIC_MATERIALIZATION_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "semantic materialization migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_remote_session_execution(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(REMOTE_SESSION_EXECUTION_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "remote Session execution migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_semantic_sync(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(SEMANTIC_SYNC_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "semantic sync migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_federation_leases(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(FEDERATION_LEASE_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "federation lease migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_fleet_operations(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(FLEET_OPERATION_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Fleet operation migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_peer_remote_sessions(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(PEER_REMOTE_SESSION_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "peer/remote Session migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}

fn migrate_domains_workspaces(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(DOMAIN_WORKSPACE_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "Domain/Workspace migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}
fn migrate_durable_runtime(c: &mut Connection) -> Result<()> {
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(DURABLE_RUNTIME_SCHEMA))?;
    let violations: i64 = db(tx.query_row(
        "SELECT count(*) FROM pragma_foreign_key_check",
        [],
        |r| r.get(0),
    ))?;
    if violations != 0 {
        return Err(Error::Storage(
            "durable runtime migration foreign-key check failed; old transaction retained",
        ));
    }
    db(tx.commit())?;
    Ok(())
}
pub(crate) fn validate_binding(b: &SessionBinding) -> Result<()> {
    if !b.working_directory.is_absolute() || !b.tool_root.is_absolute() {
        return Err(Error::Config(
            "stored execution paths must be absolute".into(),
        ));
    }
    if b.system_prompt.len() > aw_agent_core::limits::MAX_PROMPT_BYTES {
        return Err(Error::Limit("system prompt too large"));
    }
    label(&b.profile_hint, 256)?;
    label(&b.model_hint, 256)?;
    if b.destination_fingerprint.len() != 64
        || !b
            .destination_fingerprint
            .bytes()
            .all(|x| x.is_ascii_hexdigit())
    {
        return Err(Error::Config("invalid destination fingerprint".into()));
    }
    Ok(())
}
pub(crate) fn insert_node(
    c: &Connection,
    session: &str,
    node: &str,
    parent: Option<&str>,
    kind: &str,
    actor: &PrincipalId,
    payload: serde_json::Value,
) -> Result<()> {
    db(c.execute("INSERT INTO nodes(id,session_id,parent_id,kind,actor,payload,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![node,session,parent,kind,actor.as_str(),json(&payload)?,now()]))?;
    Ok(())
}
pub(crate) fn create_in(
    c: &Connection,
    owner: &PrincipalId,
    title: &str,
    b: &SessionBinding,
) -> Result<(SessionInfo, BranchInfo)> {
    let user = ensure_user_for_principal(c, owner)?;
    let realm: String = db(c.query_row(
        "SELECT realm_id FROM users WHERE user_id=?1",
        [&user],
        |r| r.get(0),
    ))?;
    let (_, workspace) = resources::ensure_default_domain_workspace(c, &user, &realm)?;
    resources::create_in_workspace_tx(c, owner, title, b, &workspace, None)
}
fn session_archived_in(
    connection: &Connection,
    actor: &PrincipalId,
    session: &str,
    viewer: &str,
) -> Result<bool> {
    let current: Option<i64> = db(connection
        .query_row(
            "SELECT CAST(json_extract(payload_json,'$.archived') AS INTEGER)
                     FROM commit_log
                     WHERE kind='session.view.changed' AND entity_type='session'
                       AND entity_id=?1
                       AND json_extract(payload_json,'$.viewer')=?2
                     ORDER BY seq DESC LIMIT 1",
            params![session, viewer],
            |row| row.get(0),
        )
        .optional())?;
    Ok(if let Some(value) = current {
        value != 0
    } else if principal_is_session_owner(connection, session, actor)? {
        let legacy: Option<String> = db(connection
            .query_row(
                "SELECT action FROM audit WHERE session_id=?1
                         AND action IN ('session.hidden','session.restored')
                         ORDER BY seq DESC LIMIT 1",
                [session],
                |row| row.get(0),
            )
            .optional())?;
        legacy.as_deref() == Some("session.hidden")
    } else {
        false
    })
}

// Authority checks need the validated Session row, not the import marker from
// its audit history. Only the full SessionInfo projection adds that marker.
struct SessionRecord {
    owner: PrincipalId,
    title: String,
    binding: SessionBinding,
    root_node: String,
    next_turn: u64,
    created_at: i64,
    updated_at: i64,
    workspace_id: String,
}

fn session_record_in(c: &Connection, id: &str) -> Result<SessionRecord> {
    let mut query = db(c.prepare_cached(
        "SELECT owner,title,binding_json,root_node,next_turn,created_at,updated_at,workspace_id
         FROM sessions WHERE id=?1",
    ))?;
    let mut rows = db(query.query([id]))?;
    let row = db(rows.next())?.ok_or(Error::Denied("session unavailable or not permitted"))?;
    let binding = db(row.get_ref(2))?
        .as_str()
        .map_err(|_| Error::Storage("invalid or unsupported stored record"))?;
    Ok(SessionRecord {
        owner: PrincipalId::new(db(row.get::<_, String>(0))?)?,
        title: db(row.get(1))?,
        binding: decode(binding)?,
        root_node: db(row.get(3))?,
        next_turn: db(row.get(4))?,
        created_at: db(row.get(5))?,
        updated_at: db(row.get(6))?,
        workspace_id: db(row.get::<_, Option<String>>(7))?
            .ok_or(Error::Storage("session missing workspace binding"))?,
    })
}

pub(crate) fn session_in(c: &Connection, id: &str) -> Result<SessionInfo> {
    session_record_in(c, id)?.into_info(c, id)
}

fn session_imported_in(c: &Connection, id: &str) -> Result<bool> {
    let mut query = db(c.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM audit WHERE session_id=?1 AND action='session.imported')",
    ))?;
    db(query.query_row([id], |r| r.get(0)))
}

impl SessionRecord {
    fn into_info(self, c: &Connection, id: &str) -> Result<SessionInfo> {
        let imported = session_imported_in(c, id)?;
        Ok(SessionInfo {
            id: id.into(),
            owner: self.owner,
            title: self.title,
            imported,
            workspace_id: self.workspace_id,
            binding: self.binding,
            root_node: self.root_node,
            next_turn: self.next_turn,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

pub(crate) fn branch_in(c: &Connection, session: &str, name_or_id: &str) -> Result<BranchInfo> {
    db(c.query_row("SELECT id,session_id,name,head,revision,active_run FROM branches WHERE session_id=?1 AND (id=?2 OR name=?2) ORDER BY CASE WHEN id=?2 THEN 0 ELSE 1 END LIMIT 1",params![session,name_or_id],|r|Ok(BranchInfo{id:r.get(0)?,session_id:r.get(1)?,name:r.get(2)?,head:r.get(3)?,revision:r.get(4)?,active_run:r.get(5)?})).optional())?.ok_or(Error::Denied("branch unavailable or not permitted"))
}

fn validate_agent_handle_component(value: &str) -> Result<()> {
    let bytes = value.as_bytes();
    if bytes.is_empty()
        || bytes.len() > 64
        || !bytes[0].is_ascii_alphanumeric()
        || !bytes[1..]
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(*byte, b'.' | b'_' | b'~' | b'-'))
    {
        return Err(Error::Storage(
            "Session-derived Agent namespace handle is not canonical",
        ));
    }
    Ok(())
}

pub(crate) fn agent_binding_in(
    c: &Connection,
    actor: &PrincipalId,
    session: &str,
    branch: &str,
) -> Result<AgentBindingInfo> {
    agent_binding_view_in(c, actor, session, branch).map(|(binding, _)| binding)
}

fn agent_binding_view_in(
    c: &Connection,
    actor: &PrincipalId,
    session: &str,
    branch: &str,
) -> Result<(AgentBindingInfo, [u8; 32])> {
    let binding = agent_binding_unchecked(c, session, branch)?;
    let access = agent_owner::authorize_access(
        c,
        actor,
        agent_owner::AgentKey::new(&binding.session_id, &binding.branch_id),
        SessionParticipationAction::View,
    )?;
    Ok((binding, access.access_generation))
}

pub(crate) fn agent_binding_unchecked(
    c: &Connection,
    session: &str,
    branch: &str,
) -> Result<AgentBindingInfo> {
    let branch = branch_in(c, session, branch)?;
    let row: Option<(String, String, String, String, i64, i64)> = db(c
        .query_row(
            "SELECT a.domain_handle,a.identity_handle,a.project_handle,a.agent_handle,
                    s.created_at,b.created_at
             FROM agent_state_current a
             JOIN sessions s ON s.id=a.session_id
             JOIN branches b ON b.id=a.branch_id AND b.session_id=a.session_id
             WHERE a.session_id=?1 AND a.branch_id=?2",
            params![session, branch.id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .optional())?;
    let Some((
        domain_handle,
        identity_handle,
        project_handle,
        agent_handle,
        session_created_at,
        branch_created_at,
    )) = row
    else {
        return Err(Error::Denied("Agent owner is unavailable or unauthorized"));
    };
    Ok(AgentBindingInfo {
        session_id: session.to_owned(),
        branch_id: branch.id,
        domain_handle,
        identity_handle,
        project_handle,
        agent_handle,
        session_created_at,
        branch_created_at,
    })
}

/// Pre-v38 Session/branch namespace derivation used only while creating the
/// rebuildable Agent exposure projection. The projection is then frozen into
/// `agent_state_current`; authoritative reads never call this after activation.
pub(crate) fn legacy_agent_binding_unchecked(
    c: &Connection,
    session: &str,
    branch: &str,
) -> Result<AgentBindingInfo> {
    let row: Option<(String, String, i64, String, i64, String, String)> = db(c
        .query_row(
            "SELECT COALESCE(s.workspace_id,''),COALESCE(s.owner_user_id,''),s.created_at,
                    b.id,b.created_at,w.domain_id,s.id
             FROM sessions s
             JOIN branches b ON b.session_id=s.id
             JOIN workspaces w ON w.workspace_id=s.workspace_id
             WHERE s.id=?1 AND (b.id=?2 OR b.name=?2)
             ORDER BY CASE WHEN b.id=?2 THEN 0 ELSE 1 END
             LIMIT 1",
            params![session, branch],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .optional())?;
    let Some((
        workspace_id,
        owner_user_id,
        session_created_at,
        branch_id,
        branch_created_at,
        domain_id,
        session_id,
    )) = row
    else {
        return Err(Error::Denied(
            "Session/branch Agent binding is unavailable or unauthorized",
        ));
    };
    if workspace_id.is_empty() || owner_user_id.is_empty() {
        return Err(Error::Storage(
            "durable Agent binding requires stable Workspace and owner user",
        ));
    }
    for value in [&domain_id, &owner_user_id, &workspace_id, &branch_id] {
        validate_agent_handle_component(value)?;
    }
    let primary: Option<(String, String)> = db(c
        .query_row(
            "SELECT s.id,b.id
             FROM sessions s
             JOIN branches b ON b.session_id=s.id
             JOIN nodes root ON root.session_id=s.id AND root.id=s.root_node
             WHERE s.workspace_id=?1 AND s.owner_user_id=?2
             ORDER BY root.seq,b.created_at,b.id
             LIMIT 1",
            params![workspace_id, owner_user_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional())?;
    let primary = primary.ok_or(Error::Storage(
        "durable Agent namespace has no primary Session/branch",
    ))?;
    let agent_handle = if primary.0 == session_id && primary.1 == branch_id {
        "0".to_owned()
    } else {
        branch_id.clone()
    };
    validate_agent_handle_component(&agent_handle)?;
    Ok(AgentBindingInfo {
        session_id,
        branch_id,
        domain_handle: domain_id,
        identity_handle: owner_user_id,
        project_handle: workspace_id,
        agent_handle,
        session_created_at,
        branch_created_at,
    })
}
pub(crate) fn node_in(c: &Connection, session: &str, id: &str) -> Result<Node> {
    let (parent, kind, actor, payload, created) = db(c.query_row(
        "SELECT parent_id,kind,actor,payload,created_at FROM nodes WHERE session_id=?1 AND id=?2",
        params![session, id],
        |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
            ))
        },
    ))?;
    Ok(Node {
        id: id.into(),
        parent_id: parent,
        kind,
        actor: PrincipalId::new(actor)?,
        payload: decode(&payload)?,
        created_at: created,
    })
}
pub(crate) fn nodes_in(c: &Connection, session: &str) -> Result<Vec<Node>> {
    let (count, bytes): (i64, i64) = db(c.query_row(
        "SELECT count(*),coalesce(sum(length(payload)),0) FROM nodes WHERE session_id=?1",
        [session],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ))?;
    if count > MAX_SESSION_NODES as i64 || bytes > MAX_EXPORT_BYTES as i64 {
        return Err(Error::Limit(
            "session tree exceeds current bounded export/view limit",
        ));
    }
    let mut q = db(c.prepare("SELECT id FROM nodes WHERE session_id=?1 ORDER BY seq"))?;
    let ids = db(db(q.query_map([session], |r| r.get::<_, String>(0)))?
        .collect::<rusqlite::Result<Vec<_>>>())?;
    ids.iter().map(|n| node_in(c, session, n)).collect()
}
fn project_agent_view_in(
    c: &Connection,
    session_id: &str,
    branch: BranchInfo,
    project: impl FnOnce(&Connection, &SessionInfo, &BranchInfo) -> Result<HistoryState>,
) -> Result<SessionView> {
    let mut session = session_in(c, session_id)?;
    // Overlay only the authorized Agent view, never the backing history.
    session.title = agent_owner::title(c, agent_owner::AgentKey::new(session_id, &branch.id))?;
    let history = project(c, &session, &branch)?;
    Conversation::validate_history(&session.binding.system_prompt, &history)?;
    Ok(SessionView {
        session,
        branch,
        history,
    })
}

fn idle_agent_branch_in(
    c: &Connection,
    actor: &PrincipalId,
    session_id: &str,
    branch_id: &str,
) -> Result<BranchInfo> {
    let branch = branch_in(c, session_id, branch_id)?;
    if branch.id != branch_id {
        return Err(Error::Denied("Agent view requires an exact branch ID"));
    }
    agent_owner::authorize_access(
        c,
        actor,
        agent_owner::AgentKey::new(session_id, branch_id),
        SessionParticipationAction::View,
    )?;
    if branch.active_run.is_some() {
        return Err(Error::Conflict(
            "branch has an active or unreconciled owner run",
        ));
    }
    Ok(branch)
}

fn read_startup_view_in(
    c: &Connection,
    actor: &PrincipalId,
    session: &str,
    branch: &str,
    source: Option<&sandbox_owner::execution::SandboxExecutionGuard<'_>>,
    startup: Option<&LocalAgentStartup>,
) -> Result<SessionView> {
    if let Some(startup) = startup {
        startup.require_current_in(c, actor)?;
    }
    // Only private legacy selection accepts a branch name.
    let view = read_branch_view_in(
        c,
        actor,
        session,
        branch,
        source.is_some() || startup.is_some(),
    )?;
    if startup.is_some() && view.history.needs_reconciliation {
        return Err(Error::Denied(
            "Agent history requires reconciliation before startup",
        ));
    }
    match source {
        Some(guard) => sandbox_owner::execution::require_future_in(
            c,
            actor,
            agent_owner::AgentKey::new(&view.session.id, &view.branch.id),
            Some(guard),
        )?,
        None => sandbox_owner::require_execution_in(c, &view.session.id)?,
    }
    Ok(view)
}

fn read_branch_view_in(
    c: &Connection,
    actor: &PrincipalId,
    session: &str,
    branch: &str,
    exact_branch_id: bool,
) -> Result<SessionView> {
    authorize(c, session, actor, false)?;
    let s = session_in(c, session)?;
    let b = branch_in(c, session, branch)?;
    if exact_branch_id && b.id != branch {
        return Err(Error::Denied("pinned view requires an exact branch ID"));
    }
    context::authorize_node(c, session, &b.head, actor)?;
    if b.active_run.is_some() {
        return Err(Error::Conflict(
            "branch has an active or unreconciled owner run",
        ));
    }
    let history = history_in(c, &s, &b)?;
    Conversation::validate_history(&s.binding.system_prompt, &history)?;
    Ok(SessionView {
        session: s,
        branch: b,
        history,
    })
}

pub(crate) fn history_in(c: &Connection, s: &SessionInfo, b: &BranchInfo) -> Result<HistoryState> {
    history_owner::effective_history(c, s, b, |_, _| Ok(()))
}
pub(crate) fn private_new(path: &Path) -> Result<File> {
    aw_platform::open_private_new(path).map_err(Into::into)
}

/// SQLite's supported rebuild procedure. Foreign keys are restored after both
/// success and rollback; unknown application/schema versions never enter here.
fn migrate_context(c: &mut Connection) -> Result<()> {
    db(c.execute_batch("PRAGMA foreign_keys=OFF;"))?;
    let result = (|| {
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        db(tx.execute_batch(CONTEXT_SCHEMA))?;
        let violations: i64 = db(tx.query_row(
            "SELECT count(*) FROM pragma_foreign_key_check",
            [],
            |r| r.get(0),
        ))?;
        if violations != 0 {
            return Err(Error::Storage(
                "context migration foreign-key check failed; old transaction retained",
            ));
        }
        db(tx.commit())?;
        Ok(())
    })();
    let restore = db(c.execute_batch("PRAGMA foreign_keys=ON;"));
    result?;
    restore?;
    Ok(())
}

/// Seed a historical Session before later migrations assign its durable owners.
#[cfg(test)]
fn seed_v1_session(
    c: &mut Connection,
    owner: &PrincipalId,
    binding: &SessionBinding,
) -> resources::SessionCandidateIds {
    initialize_through(c, 1).unwrap();
    let ids = resources::mint_session_candidate_ids().unwrap();
    let tx = c.transaction().unwrap();
    tx.execute(
        "INSERT INTO sessions(id,owner,title,binding_json,root_key,root_node,created_at,updated_at)
         VALUES(?1,?2,'fixture',?3,?4,?5,1,1)",
        params![
            ids.session,
            owner.as_str(),
            json(binding).unwrap(),
            key(binding).unwrap(),
            ids.root
        ],
    )
    .unwrap();
    insert_node(
        &tx,
        &ids.session,
        &ids.root,
        None,
        "root",
        owner,
        serde_json::json!({"format":"aw.session","version":1}),
    )
    .unwrap();
    tx.execute(
        "INSERT INTO branches(id,session_id,name,head,created_at) VALUES(?1,?2,'main',?3,1)",
        params![ids.branch, ids.session, ids.root],
    )
    .unwrap();
    tx.commit().unwrap();
    ids
}

#[cfg(test)]
fn remove_post_v71_fixture_objects(c: &Connection) {
    c.execute_batch(
        "ALTER TABLE agent_event_inputs RENAME COLUMN source_scope_ref TO source_agent_ref;
                     DROP TABLE agent_extension_state_log;
                     DROP TABLE IF EXISTS web_input_parts;
                     DROP TABLE IF EXISTS file_change_details;
                     DROP TABLE durable_source_cancellations;
                     DROP TABLE durable_source_jobs;
                     DROP TABLE event_one_shot_subscriptions;
                     DROP TABLE event_read_checkpoint_key;",
    )
    .unwrap();
}

/// Recreate the state before the v67 indexes and later projection tables.
#[cfg(test)]
fn remove_post_v66_fixture_objects(c: &Connection) {
    remove_post_v71_fixture_objects(c);
    c.execute_batch(
        "DROP TABLE context_prompt_projections;
         DROP INDEX commit_log_auxiliary_target;
         DROP INDEX commit_log_auxiliary_operation;
         DROP INDEX context_plans_by_target;
         DROP INDEX context_operations_by_plan_state;",
    )
    .unwrap();
}

#[cfg(test)]
fn remove_post_v54_fixture_objects(c: &Connection) {
    remove_post_v62_fixture_objects(c);
    c.execute_batch(
        "DROP TABLE node_context_disclosure;
         DROP TABLE context_plan_disclosure;
         DROP TABLE agent_vault_grants_current;
         DROP TABLE agent_sandbox_grants_current;
         DROP INDEX construction_legacy_actor;
         DROP INDEX construction_source_prepare_id;
         DROP INDEX construction_receipt_replay;
         DROP TABLE checkpoint_sources;
         DROP TABLE checkpoints;
         DROP TABLE sandbox_source_bindings_current;",
    )
    .unwrap();
}

#[cfg(test)]
fn remove_post_v62_fixture_objects(c: &Connection) {
    remove_post_v66_fixture_objects(c);
    c.execute_batch(
        "DROP TABLE routing_harness_constraints;
         DROP TABLE pipeline_harness_constraints;
         DROP TRIGGER pipeline_step_agent_target_immutable;
         DROP TRIGGER pipeline_step_native_run_immutable;
         DROP INDEX pipeline_step_native_run;
         ALTER TABLE pipeline_step_attempts DROP COLUMN native_run_id;
         ALTER TABLE pipeline_step_attempts DROP COLUMN agent_prompt_sha256;
         ALTER TABLE pipeline_step_attempts DROP COLUMN agent_branch_id;
         ALTER TABLE pipeline_step_attempts DROP COLUMN agent_session_id;
         ALTER TABLE pipeline_runs DROP COLUMN harness_constraint_version;
         DROP TABLE run_harness;
         ALTER TABLE agent_state_current DROP COLUMN harness_binding_rev;
         ALTER TABLE agent_state_current DROP COLUMN desired_harness_revision;
         DROP TABLE harness_candidates;",
    )
    .unwrap();
}

#[cfg(test)]
mod session_view_regressions {
    use super::*;

    fn binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/fixture"),
            tool_root: PathBuf::from("/fixture"),
            system_prompt: String::new(),
            profile_hint: "fixture".into(),
            model_hint: "m".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    fn read_fixture() -> (SessionStore, PrincipalId, SessionInfo, BranchInfo) {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("view-owner").unwrap();
        let (session, branch) = store.create(&actor, "same title", binding()).unwrap();
        (store, actor, session, branch)
    }

    #[test]
    fn tool_declaration_reader_upgrade_preserves_original_node_bytes() {
        let (store, actor, session, branch) = read_fixture();
        let mut c = store.connection().unwrap();
        insert_node(
            &c,
            &session.id,
            "n_legacy_declaration",
            Some(&branch.head),
            "prompt",
            &actor,
            serde_json::json!({"prompt":"legacy declaration unknown"}),
        )
        .unwrap();
        let before: (String, String) = c
            .query_row(
                "SELECT payload, kind FROM nodes WHERE id='n_legacy_declaration'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        remove_post_v71_fixture_objects(&c);
        c.execute_batch(
            "PRAGMA user_version=70;
            UPDATE store_meta SET value='70' WHERE key='schema_epoch';
            UPDATE schema_meta SET schema_epoch=70,activation_epoch=70 WHERE singleton=1;
            UPDATE migration_lease SET current_epoch=70 WHERE singleton=1;",
        )
        .unwrap();
        initialize(&mut c).unwrap();
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            LATEST_SCHEMA_VERSION
        );
        let after: (String, String) = c
            .query_row(
                "SELECT payload, kind FROM nodes WHERE id='n_legacy_declaration'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(after, before);
    }

    #[test]
    fn prompt_projection_upgrade_preserves_legacy_membership_and_exact_order() {
        let full = |artifact_ids| context::PromptContextProjection {
            artifact_ids,
            prefix_bytes: None,
        };
        let (store, actor, session, branch) = read_fixture();
        let mut c = store.connection().unwrap();
        for prompt in ["n_projection", "n_empty_projection"] {
            insert_node(
                &c,
                &session.id,
                prompt,
                Some(&branch.head),
                "prompt",
                &actor,
                serde_json::json!({"prompt": "original"}),
            )
            .unwrap();
        }
        for artifact in ["ca_projection_a", "ca_projection_b"] {
            c.execute(
                "INSERT INTO context_artifacts(id,owner,plan_id,operation_id,body,created_at)
                 VALUES(?1,?2,NULL,NULL,'{}',1)",
                params![artifact, actor.as_str()],
            )
            .unwrap();
            c.execute(
                "INSERT INTO context_prompt_attachments(prompt_node,artifact_id) VALUES('n_projection',?1)",
                [artifact],
            ).unwrap();
        }
        let before = node_in(&c, &session.id, "n_projection").unwrap();
        remove_post_v71_fixture_objects(&c);
        c.execute_batch(
            "DROP TABLE context_prompt_projections;
             PRAGMA user_version=68;
             UPDATE store_meta SET value='68' WHERE key='schema_epoch';
             UPDATE schema_meta SET schema_epoch=68,activation_epoch=68 WHERE singleton=1;
             UPDATE migration_lease SET current_epoch=68 WHERE singleton=1;",
        )
        .unwrap();
        initialize(&mut c).unwrap();
        assert_eq!(
            c.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            LATEST_SCHEMA_VERSION,
        );
        assert_eq!(
            node_in(&c, &session.id, "n_projection").unwrap().payload,
            before.payload
        );
        assert_eq!(
            context::prompt_projection(&c, "n_projection").unwrap(),
            None
        );
        assert_eq!(
            context::prompt_artifacts(&c, "n_projection").unwrap(),
            ["ca_projection_a", "ca_projection_b"]
        );
        let exact = vec![
            "ca_projection_b".into(),
            "ca_projection_a".into(),
            "ca_projection_b".into(),
        ];
        context::record_prompt_projection(&c, "n_projection", &full(exact.clone())).unwrap();
        context::record_prompt_projection(&c, "n_projection", &full(exact.clone())).unwrap();
        assert_eq!(
            context::prompt_projection(&c, "n_projection").unwrap(),
            Some(full(exact.clone()))
        );
        assert_eq!(
            context::prompt_artifacts(&c, "n_projection").unwrap(),
            exact
        );
        assert!(context::record_prompt_projection(
            &c,
            "n_projection",
            &full(vec!["ca_projection_a".into()])
        )
        .is_err());
        assert!(matches!(
            context::record_prompt_projection(
                &c,
                "n_projection",
                &full(vec![
                    "ca_projection_a".into(),
                    "ca_projection_b".into(),
                    "ca_projection_b".into()
                ])
            ),
            Err(Error::Conflict(_))
        ));
        assert!(context::record_prompt_projection(
            &c,
            "n_projection",
            &full(vec!["ca_projection_a".into(); 9])
        )
        .is_err());
        assert!(
            context::record_prompt_projection(&c, &session.root_node, &full(Vec::new())).is_err()
        );
        assert_eq!(
            context::prompt_projection(&c, "n_empty_projection").unwrap(),
            None
        );
        context::record_prompt_projection(&c, "n_empty_projection", &full(Vec::new())).unwrap();
        assert_eq!(
            context::prompt_projection(&c, "n_empty_projection").unwrap(),
            Some(full(Vec::new()))
        );
        assert!(c.execute("UPDATE context_prompt_projections SET artifact_ids_json='[]' WHERE prompt_node='n_projection'", []).is_err());
        assert!(c
            .execute(
                "DELETE FROM context_prompt_projections WHERE prompt_node='n_projection'",
                []
            )
            .is_err());
        // Exercise the actual 69 -> 70 migration with retained exact full rows.
        let old_bytes: String = c.query_row(
            "SELECT artifact_ids_json FROM context_prompt_projections WHERE prompt_node='n_projection'",
            [], |row| row.get(0),
        ).unwrap();
        remove_post_v71_fixture_objects(&c);
        c.execute_batch(
            "ALTER TABLE context_prompt_projections DROP COLUMN prefix_bytes_json;
             PRAGMA user_version=69;
             UPDATE store_meta SET value='69' WHERE key='schema_epoch';
             UPDATE schema_meta SET schema_epoch=69,activation_epoch=69 WHERE singleton=1;
             UPDATE migration_lease SET current_epoch=69 WHERE singleton=1;",
        )
        .unwrap();
        initialize(&mut c).unwrap();
        let upgraded: (String, Option<String>) = c.query_row(
            "SELECT artifact_ids_json,prefix_bytes_json FROM context_prompt_projections WHERE prompt_node='n_projection'",
            [], |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap();
        assert_eq!(upgraded, (old_bytes, None));
        assert_eq!(
            context::prompt_projection(&c, "n_projection").unwrap(),
            Some(full(exact))
        );
        assert!(c.execute("UPDATE context_prompt_projections SET prefix_bytes_json='[1,null,null]' WHERE prompt_node='n_projection'", []).is_err());
        assert!(c
            .execute(
                "DELETE FROM context_prompt_projections WHERE prompt_node='n_projection'",
                []
            )
            .is_err());
    }

    #[test]
    fn prompt_prefix_evidence_requires_canonical_strict_utf8_bounds() {
        let projection = context::PromptContextProjection {
            artifact_ids: vec!["ca_same".into(), "ca_same".into()],
            prefix_bytes: Some(vec![Some(2), None]),
        };
        assert_eq!(projection.text_at(0, "évidence").unwrap(), "é");
        assert_eq!(projection.text_at(1, "évidence").unwrap(), "évidence");
        for prefixes in [
            vec![],
            vec![None, None],
            vec![Some(0), None],
            vec![Some(1), None],
            vec![Some("évidence".len()), None],
            vec![Some(100), None],
        ] {
            let invalid = context::PromptContextProjection {
                artifact_ids: projection.artifact_ids.clone(),
                prefix_bytes: Some(prefixes),
            };
            assert!(invalid.text_at(0, "évidence").is_err());
        }
        let whitespace = context::PromptContextProjection {
            artifact_ids: vec!["ca_space".into()],
            prefix_bytes: Some(vec![Some(2)]),
        };
        assert!(whitespace.text_at(0, "  evidence").is_err());
        let full = context::PromptContextProjection {
            artifact_ids: projection.artifact_ids,
            prefix_bytes: None,
        };
        assert_eq!(full.text_at(0, "évidence").unwrap(), "évidence");
    }

    #[test]
    fn auxiliary_quiescence_upgrade_preserves_original_facts_and_uses_owner_indexes() {
        let (store, actor, session, branch) = read_fixture();
        let mut c = store.connection().unwrap();
        let original = serde_json::json!({
            "session_id": session.id,
            "branch_id": branch.id,
            "operation_id": "aux_upgrade",
            "kind": "side",
            "input_sha256": "a".repeat(64),
        });
        durability::commit_event(
            &c,
            &durability::tx_id().unwrap(),
            "auxiliary.started",
            "session",
            &session.id,
            Some(&actor),
            original.clone(),
        )
        .unwrap();
        remove_post_v71_fixture_objects(&c);
        c.execute_batch(
            "DROP TABLE context_prompt_projections;
             DROP INDEX commit_log_auxiliary_target;
             DROP INDEX commit_log_auxiliary_operation;
             PRAGMA user_version=67;
             UPDATE store_meta SET value='67' WHERE key='schema_epoch';
             UPDATE schema_meta SET schema_epoch=67,activation_epoch=67 WHERE singleton=1;
             UPDATE migration_lease SET current_epoch=67 WHERE singleton=1;",
        )
        .unwrap();
        initialize(&mut c).unwrap();
        assert_eq!(
            c.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            LATEST_SCHEMA_VERSION
        );
        let query = auxiliary::PENDING_ON_BRANCH;
        let pending = |c: &Connection, branch: &str| {
            c.query_row(query, params![session.id, branch], |r| {
                r.get::<_, String>(0)
            })
            .optional()
            .unwrap()
        };
        assert_eq!(pending(&c, &branch.id).as_deref(), Some("aux_upgrade"));
        assert!(pending(&c, "another-branch").is_none());
        let details: Vec<String> = c
            .prepare(&format!("EXPLAIN QUERY PLAN {query}"))
            .unwrap()
            .query_map(params![session.id, branch.id], |row| row.get(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        for index in [
            "commit_log_auxiliary_target",
            "commit_log_auxiliary_operation",
        ] {
            assert!(
                details.iter().any(|detail| detail.contains(index)),
                "{details:?}"
            );
        }
        initialize(&mut c).unwrap();
        let retained: String = c
            .query_row(
                "SELECT payload_json FROM commit_log WHERE kind='auxiliary.started'
                 AND json_extract(payload_json,'$.operation_id')='aux_upgrade'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(decode::<serde_json::Value>(&retained).unwrap(), original);
        durability::commit_event(
            &c,
            &durability::tx_id().unwrap(),
            "auxiliary.finished",
            "session",
            &session.id,
            Some(&actor),
            serde_json::json!({"operation_id": "aux_upgrade", "metadata": null}),
        )
        .unwrap();
        assert!(pending(&c, &branch.id).is_none());
    }

    #[test]
    fn legacy_auxiliary_intent_requires_authoritative_recovery_without_replay() {
        let (store, actor, session, branch) = read_fixture();
        let c = store.connection().unwrap();
        durability::commit_event(
            &c,
            &durability::tx_id().unwrap(),
            "auxiliary.started",
            "session",
            &session.id,
            Some(&actor),
            serde_json::json!({
                "session_id": session.id,
                "branch_id": branch.id,
                "operation_id": "aux_legacy",
                "kind": "side",
                "input_sha256": "b".repeat(64),
            }),
        )
        .unwrap();
        let pin = aw_agent_core::HarnessExecutionPin {
            revision: "r1".into(),
            digest: "a".repeat(64),
            binding_revision: 1,
        };
        let activate =
            || auxiliary::require_change_boundary_in(&c, &session.id, &branch.id, Some(&pin));
        assert!(activate().is_err());
        assert!(auxiliary::recover_in(&c, true).is_err());
        assert!(activate().is_err());
        auxiliary::recover_in(&c, false).unwrap();
        activate().unwrap();
        auxiliary::recover_in(&c, false).unwrap();
        let (count, payload): (i64, String) = c
            .query_row(
                "SELECT count(*),payload_json FROM commit_log
                 WHERE kind='auxiliary.finished'
                   AND json_extract(payload_json,'$.operation_id')='aux_legacy'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(count, 1);
        let payload: serde_json::Value = decode(&payload).unwrap();
        assert_eq!(payload["interrupted"], true);
        assert!(payload["metadata"].is_null());
        assert!(payload["error"].as_str().unwrap().contains("no replay"));
        drop(c);
        assert!(store
            .auxiliary_harness_admission(&actor, "aux_legacy")
            .unwrap()
            .is_none());
    }

    #[test]
    fn context_quiescence_upgrade_preserves_original_work_and_uses_target_indexes() {
        let (store, actor, session, branch) = read_fixture();
        let mut c = store.connection().unwrap();
        let body = json(&serde_json::json!({
            "target": {
                "session_id": session.id,
                "branch_id": branch.id,
                "head": branch.head,
                "revision": branch.revision,
            }
        }))
        .unwrap();
        c.execute(
            "INSERT INTO context_plans(id,actor,target_session,body,digest,created_at)
             VALUES('cp_upgrade',?1,?2,?3,?4,1)",
            params![actor.as_str(), session.id, body, "a".repeat(64)],
        )
        .unwrap();
        c.execute(
            "INSERT INTO context_operations(id,actor,request_id,plan_id,fingerprint,turn_id,state,created_at)
             VALUES('cs_upgrade',?1,'upgrade','cp_upgrade','original',1,'started',1)",
            [actor.as_str()],
        )
        .unwrap();
        remove_post_v66_fixture_objects(&c);
        c.execute_batch(
            "PRAGMA user_version=66;
             UPDATE store_meta SET value='66' WHERE key='schema_epoch';
             UPDATE schema_meta SET schema_epoch=66,activation_epoch=66 WHERE singleton=1;
             UPDATE migration_lease SET current_epoch=66 WHERE singleton=1;",
        )
        .unwrap();
        initialize(&mut c).unwrap();
        assert_eq!(
            c.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            LATEST_SCHEMA_VERSION
        );
        let pin = aw_agent_core::HarnessExecutionPin {
            revision: "original".into(),
            digest: "a".repeat(64),
            binding_revision: 1,
        };
        let activate = |branch| {
            context::operations::require_change_boundary_in(
                &c,
                agent_owner::AgentKey::new(&session.id, branch),
                Some(&pin),
            )
        };
        assert!(
            matches!(activate(&branch.id), Err(Error::Conflict(_))),
            "legacy intent has no native pin"
        );
        activate("another-branch").unwrap();
        let query = context::operations::STARTED_ON_TARGET;
        let details: Vec<String> = c
            .prepare(&format!("EXPLAIN QUERY PLAN {query}"))
            .unwrap()
            .query_map(params![session.id, branch.id], |row| row.get(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        for index in [
            "context_plans_by_target",
            "context_operations_by_plan_state",
        ] {
            assert!(
                details.iter().any(|detail| detail.contains(index)),
                "{details:?}"
            );
        }
        initialize(&mut c).unwrap();
        let retained: (String, String, String) = c
            .query_row(
                "SELECT p.body,o.fingerprint,o.state FROM context_operations o
                 JOIN context_plans p ON p.id=o.plan_id WHERE o.id='cs_upgrade'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(retained, (body, "original".into(), "started".into()));
    }

    #[test]
    fn branch_view_requires_exact_scoped_ids_and_keeps_activation_name_compatibility() {
        let (store, actor, session, branch) = read_fixture();
        let (other, other_branch) = store.create(&actor, "same title", binding()).unwrap();
        let fork = store
            .fork(&actor, &session.id, "review", &session.root_node)
            .unwrap();
        assert_eq!(
            store
                .read_branch_view(&actor, &session.id, &branch.id)
                .unwrap()
                .branch
                .id,
            branch.id
        );
        assert_eq!(
            store
                .read_branch_view(&actor, &session.id, &fork.id)
                .unwrap()
                .branch
                .id,
            fork.id
        );
        assert!(store.read_branch_view(&actor, &session.id, "main").is_err());
        assert!(store
            .read_branch_view(&actor, &session.id, "review")
            .is_err());
        assert!(store
            .read_branch_view(&actor, &session.id, &other_branch.id)
            .is_err());
        assert!(store
            .read_branch_view(&actor, &other.id, &branch.id)
            .is_err());
        assert_eq!(
            store
                .activate(&actor, &session.id, "main")
                .unwrap()
                .0
                .branch
                .id,
            branch.id
        );
    }

    #[test]
    fn branch_view_rechecks_read_membership_and_never_creates_effect_intent() {
        let (store, owner, session, branch) = read_fixture();
        let member = PrincipalId::new("view-member").unwrap();
        assert!(store
            .read_branch_view(&member, &session.id, &branch.id)
            .is_err());
        store
            .grant(&owner, &session.id, &member, Some(false))
            .unwrap();
        let counts = || {
            let c = store.connection().unwrap();
            [
                "sessions",
                "branches",
                "nodes",
                "runs",
                "invocation_receipts",
                "commit_log",
            ]
            .iter()
            .map(|table| {
                c.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap()
            })
            .collect::<Vec<_>>()
        };
        let before = counts();
        for _ in 0..3 {
            let view = store
                .read_branch_view(&member, &session.id, &branch.id)
                .unwrap();
            assert_eq!(view.session.id, session.id);
            assert_eq!(view.branch.revision, branch.revision);
            assert!(view.history.turns.is_empty());
        }
        assert_eq!(counts(), before);
        store.grant(&owner, &session.id, &member, None).unwrap();
        assert!(store
            .read_branch_view(&member, &session.id, &branch.id)
            .is_err());
    }

    #[test]
    fn branch_activity_needs_both_gates_and_never_loads_a_sibling() {
        let (store, owner, session, branch) = read_fixture();
        let member = PrincipalId::new("activity-reader").unwrap();
        let sibling = store
            .fork(&owner, &session.id, "sibling", &session.root_node)
            .unwrap();
        let read = |viewer, id: &str| store.agent_branch_activity(viewer, &session.id, id);
        let idle = AgentBranchActivity {
            next_turn: session.next_turn,
            has_active_run: false,
            active_turn: None,
        };
        assert_eq!(read(&owner, &sibling.id).unwrap(), idle);
        assert!(matches!(read(&owner, &branch.name), Err(Error::Denied(_))));
        store
            .grant(&owner, &session.id, &member, Some(false))
            .unwrap();
        assert!(store.session(&member, &session.id).is_ok());
        assert!(matches!(read(&member, &branch.id), Err(Error::Denied(_))));
        let rev = store
            .agent_public_revision(&owner, &session.id, &branch.id)
            .unwrap();
        store
            .set_agent_collaboration_access(
                &owner,
                &session.id,
                &branch.id,
                &member,
                SessionParticipationPermissions::VIEW_ONLY,
                rev,
            )
            .unwrap();
        assert_eq!(read(&member, &branch.id).unwrap(), idle);
        store.grant(&owner, &session.id, &member, None).unwrap();
        store
            .authorize_agent_access(
                &member,
                &session.id,
                &branch.id,
                SessionParticipationAction::View,
            )
            .unwrap();
        assert!(matches!(read(&member, &branch.id), Err(Error::Denied(_))));

        // A directory read trips on the sibling. The exact branch read must not.
        store.connection().unwrap().execute_batch(
            "CREATE TEMP VIEW branches AS SELECT id,session_id,name,head,revision,created_at,
             CASE WHEN name='sibling' THEN json('not-json') ELSE active_run END AS active_run FROM main.branches"
        ).unwrap();
        assert!(store.branches(&owner, &session.id).is_err());
        assert_eq!(read(&owner, &branch.id).unwrap(), idle);
    }

    #[test]
    fn branch_view_preserves_active_run_fence_and_inspectable_unreconciled_history() {
        let (store, actor, session, branch) = read_fixture();
        let flag =
            |viewer, id: &str| store.idle_agent_needs_reconciliation(viewer, &session.id, id);
        assert!(!flag(&actor, &branch.id).unwrap());
        assert!(matches!(flag(&actor, &branch.name), Err(Error::Denied(_))));
        let other = PrincipalId::new("no-agent-view").unwrap();
        assert!(matches!(flag(&other, &branch.id), Err(Error::Denied(_))));
        {
            let c = store.connection().unwrap();
            c.execute(
                "UPDATE branches SET active_run='unreconciled-owner-run' WHERE id=?1",
                [&branch.id],
            )
            .unwrap();
        }
        assert!(matches!(
            store.read_branch_view(&actor, &session.id, &branch.id),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(flag(&actor, &branch.id), Err(Error::Conflict(_))));
        assert_eq!(
            store
                .agent_branch_activity(&actor, &session.id, &branch.id)
                .unwrap(),
            AgentBranchActivity {
                next_turn: session.next_turn,
                has_active_run: true,
                active_turn: None
            }
        );
        assert!(store.branches(&actor, &session.id).unwrap()[0]
            .active_run
            .is_some());
        {
            let c = store.connection().unwrap();
            c.execute(
                "UPDATE branches SET active_run=NULL WHERE id=?1",
                [&branch.id],
            )
            .unwrap();
            c.execute(
                "UPDATE sessions SET import_review_needed=1 WHERE id=?1",
                [&session.id],
            )
            .unwrap();
        }
        assert!(
            store
                .read_branch_view(&actor, &session.id, &branch.id)
                .unwrap()
                .history
                .needs_reconciliation
        );
        assert!(
            store
                .activate(&actor, &session.id, &branch.id)
                .unwrap()
                .0
                .history
                .needs_reconciliation
        );

        // Fail every payload projection without changing any durable node.
        store.connection().unwrap().execute_batch(
            "CREATE TEMP VIEW nodes AS SELECT seq,id,session_id,parent_id,kind,actor,created_at,
             json('not-json') AS payload FROM main.nodes",
        ).unwrap();
        assert!(flag(&actor, &branch.id).unwrap());
        assert!(store
            .read_agent_branch_view(&actor, &session.id, &branch.id)
            .is_err());
    }

    #[test]
    fn branch_view_does_not_reinstate_suspended_identity() {
        let (store, actor, session, branch) = read_fixture();
        let user = store.current_user(&actor).unwrap();
        {
            let c = store.connection().unwrap();
            c.execute(
                "UPDATE users SET status='suspended' WHERE user_id=?1",
                [&user.user_id],
            )
            .unwrap();
        }
        assert!(matches!(
            store.read_branch_view(&actor, &session.id, &branch.id),
            Err(Error::Denied(_))
        ));
    }

    #[test]
    fn branch_view_keeps_restored_history_validation() {
        for oversized in [false, true] {
            let (store, actor, session, branch) = read_fixture();
            let turn = aw_agent_core::Turn {
                id: 1,
                prompt: "prompt".into(),
                answer: if oversized {
                    "x".repeat(aw_agent_core::limits::MAX_OUTPUT_BYTES + 1)
                } else {
                    "answer".into()
                },
                model: "fixture".into(),
                profile: if oversized {
                    "fixture".into()
                } else {
                    String::new()
                },
                outcome: aw_agent_core::Outcome::Completed,
                meta: None,
                error: None,
                actor: None,
                tool_records: vec![],
                invocations: vec![],
                context_messages: vec![],
                needs_reconciliation: false,
            };
            {
                let c = store.connection().unwrap();
                c.execute("INSERT INTO nodes(id,session_id,parent_id,kind,actor,payload,created_at) VALUES('view-prompt',?1,?2,'prompt',?3,'{}',1)",
                    params![session.id, session.root_node, actor.as_str()]).unwrap();
                c.execute("INSERT INTO nodes(id,session_id,parent_id,kind,actor,payload,created_at) VALUES('view-turn',?1,'view-prompt','turn',?2,?3,1)",
                    params![session.id, actor.as_str(), json(&turn).unwrap()]).unwrap();
                c.execute(
                    "UPDATE branches SET head='view-turn',revision=revision+1 WHERE id=?1",
                    [&branch.id],
                )
                .unwrap();
                c.execute("UPDATE sessions SET next_turn=2 WHERE id=?1", [&session.id])
                    .unwrap();
            }
            assert!(store
                .read_branch_view(&actor, &session.id, &branch.id)
                .is_err());
            assert!(store.activate(&actor, &session.id, &branch.id).is_err());
        }
    }

    #[test]
    fn legacy_owner_hidden_audit_migrates_to_owner_archive_without_hiding_members() {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("owner").unwrap();
        let member = PrincipalId::new("member").unwrap();
        let (session, _) = store.create(&owner, "fixture", binding()).unwrap();
        store
            .grant(&owner, &session.id, &member, Some(true))
            .unwrap();

        {
            let mut connection = store.connection().unwrap();
            let tx = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            audit(
                &tx,
                &session.id,
                &owner,
                "session.hidden",
                serde_json::json!({"visible_in_session_list": false}),
            )
            .unwrap();
            tx.commit().unwrap();
        }

        assert!(store.list(&owner).unwrap().is_empty());
        assert_eq!(store.list_archived(&owner).unwrap().len(), 1);
        assert_eq!(
            store.list(&member).unwrap().len(),
            1,
            "legacy owner presentation state must no longer hide a member's view"
        );
        assert!(store.list_archived(&member).unwrap().is_empty());

        store
            .set_session_archived(&owner, &session.id, false)
            .unwrap();
        assert_eq!(store.list(&owner).unwrap().len(), 1);
        assert!(store.list_archived(&owner).unwrap().is_empty());
    }
}

#[cfg(test)]
mod phase30_authorization_regressions {
    use super::*;

    fn fixture_binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/fixture"),
            tool_root: PathBuf::from("/fixture"),
            system_prompt: String::new(),
            profile_hint: "fixture".into(),
            model_hint: "m".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    #[test]
    fn stable_projection_blocks_historical_raw_principal_after_user_suspension() {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("unix:1000").unwrap();
        let (session, _) = store
            .create(&owner, "stable auth fixture", fixture_binding())
            .unwrap();
        let owner_user = store.current_user(&owner).unwrap();
        let stable = stable_user_principal(&owner_user.user_id).unwrap();

        {
            let c = store.connection().unwrap();
            c.execute(
                "UPDATE users SET status='suspended' WHERE user_id=?1",
                [&owner_user.user_id],
            )
            .unwrap();
        }

        assert!(matches!(
            store.session(&owner, &session.id),
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            store.session(&stable, &session.id),
            Err(Error::Denied(_))
        ));
        assert!(store.list(&owner).unwrap().is_empty());
        let c = store.connection().unwrap();
        assert!(ensure_user_for_principal(&c, &owner).is_err());
        let bindings: i64 = c
            .query_row(
                "SELECT count(*) FROM user_identities WHERE external_key=?1",
                [owner.as_str()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(bindings, 1);
    }

    #[test]
    fn suspended_member_cannot_fall_back_to_historical_member_principal() {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("unix:1000").unwrap();
        let member = PrincipalId::new("internal:fixture:member").unwrap();
        let (session, _) = store
            .create(&owner, "member auth fixture", fixture_binding())
            .unwrap();
        store
            .grant(&owner, &session.id, &member, Some(true))
            .unwrap();
        assert!(store.session(&member, &session.id).is_ok());
        let member_user = store.current_user(&member).unwrap();

        {
            let c = store.connection().unwrap();
            c.execute(
                "UPDATE users SET status='suspended' WHERE user_id=?1",
                [&member_user.user_id],
            )
            .unwrap();
        }

        assert!(matches!(
            store.session(&member, &session.id),
            Err(Error::Denied(_))
        ));
        assert!(store.list(&member).unwrap().is_empty());
    }
}

#[cfg(test)]
mod phase30_migration_regressions {
    use super::*;

    fn v14_connection() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
            .unwrap();
        for schema in [
            SCHEMA,
            CONTEXT_SCHEMA,
            DURABLE_RUNTIME_SCHEMA,
            DOMAIN_WORKSPACE_SCHEMA,
            PEER_REMOTE_SESSION_SCHEMA,
            FLEET_OPERATION_SCHEMA,
            FEDERATION_LEASE_SCHEMA,
            SEMANTIC_SYNC_SCHEMA,
            REMOTE_SESSION_EXECUTION_SCHEMA,
            SEMANTIC_MATERIALIZATION_SCHEMA,
            DOMAIN_AUTHORITY_SCHEMA,
            DOMAIN_AUTHORITY_REPLICA_SCHEMA,
            WORKSPACE_WRITER_SCHEMA,
            WORKSPACE_REPLICA_SCHEMA,
        ] {
            c.execute_batch(schema).unwrap();
        }
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            14
        );
        c
    }

    #[test]
    fn v14_immutable_context_rows_backfill_to_v15_transactionally() {
        let mut c = v14_connection();
        let tx = c.transaction().unwrap();
        tx.execute(
            "INSERT INTO users(user_id,realm_id,status,display_json,security_epoch,created_at) VALUES('usr_fixture','local','active','{}',1,1)",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO user_identities(identity_id,user_id,kind,external_key,verified_at,status) VALUES('ident_fixture','usr_fixture','legacy_principal','unix:1000',1,'active')",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO sessions(id,owner,title,binding_json,root_key,root_node,next_turn,import_review_needed,created_at,updated_at,owner_user_id,workspace_id) VALUES('s_fixture','unix:1000','fixture','{}','rk','n_root',1,0,1,1,'usr_fixture',NULL)",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO nodes(id,session_id,parent_id,kind,actor,payload,created_at) VALUES('n_root','s_fixture',NULL,'root','unix:1000','{}',1)",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO context_plans(id,actor,target_session,body,digest,created_at) VALUES('cp_fixture','unix:1000','s_fixture','{}',?1,1)",
            ["0".repeat(64)],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO context_operations(id,actor,request_id,plan_id,fingerprint,turn_id,state,created_at) VALUES('cs_fixture','unix:1000','req','cp_fixture','fp',1,'failed',1)",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO context_artifacts(id,owner,plan_id,operation_id,body,created_at) VALUES('ca_fixture','unix:1000','cp_fixture',NULL,'{}',1)",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO context_applications(actor,request_id,fingerprint,artifact_id,result_json,created_at) VALUES('unix:1000','apply','fp','ca_fixture','{}',1)",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO context_source_grants(session_id,principal,accounts_json,grant_id) VALUES('s_fixture','unix:1000','[]','release_fixture')",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO context_derivations(node_id,source_session,requester,grant_id) VALUES('n_root','s_fixture','unix:1000','release_fixture')",
            [],
        )
        .unwrap();
        tx.commit().unwrap();

        migrate_identity_continuity(&mut c).unwrap();
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            15
        );
        for (table, column, predicate) in [
            ("context_plans", "actor_user_id", "id='cp_fixture'"),
            ("context_operations", "actor_user_id", "id='cs_fixture'"),
            ("context_artifacts", "owner_user_id", "id='ca_fixture'"),
            (
                "context_applications",
                "actor_user_id",
                "request_id='apply'",
            ),
            (
                "context_source_grants",
                "principal_user_id",
                "grant_id='release_fixture'",
            ),
            (
                "context_derivations",
                "requester_user_id",
                "grant_id='release_fixture'",
            ),
        ] {
            let sql = format!("SELECT {column} FROM {table} WHERE {predicate}");
            let value: String = c.query_row(&sql, [], |r| r.get(0)).unwrap();
            assert_eq!(value, "usr_fixture", "{table}.{column}");
        }

        // Migration restores the original immutable boundaries.
        assert!(c
            .execute(
                "UPDATE context_plans SET actor='unix:2000' WHERE id='cp_fixture'",
                []
            )
            .is_err());
        assert!(c
            .execute(
                "UPDATE context_applications SET actor='unix:2000' WHERE request_id='apply'",
                []
            )
            .is_err());
        assert!(c
            .execute(
                "UPDATE context_operations SET actor_user_id='usr_fixture' WHERE id='cs_fixture'",
                []
            )
            .is_err());
        assert!(c
            .execute(
                "UPDATE context_artifacts SET owner_user_id='usr_fixture' WHERE id='ca_fixture'",
                []
            )
            .is_err());
        assert!(c
            .execute("UPDATE context_derivations SET requester_user_id='usr_fixture' WHERE grant_id='release_fixture'", [])
            .is_err());

        // Legacy replica rows that could not be resolved during migration may
        // learn their stable user projection exactly once from later verified
        // semantic evidence.
        c.execute(
            "INSERT INTO users(user_id,realm_id,status,display_json,security_epoch,created_at) VALUES('usr_remote','remote','active','{}',1,99)",
            [],
        )
        .unwrap();
        c.execute(
            "INSERT INTO context_artifacts(id,owner,plan_id,operation_id,body,created_at,owner_user_id) VALUES('ca_remote','unix:2000',NULL,NULL,'{}',2,NULL)",
            [],
        )
        .unwrap();
        c.execute(
            "UPDATE context_artifacts SET owner_user_id='usr_remote' WHERE id='ca_remote'",
            [],
        )
        .unwrap();
        assert!(c
            .execute(
                "UPDATE context_artifacts SET owner_user_id='usr_fixture' WHERE id='ca_remote'",
                [],
            )
            .is_err());

        // Stable requester identity is part of derivation inheritance now.
        c.execute(
            "INSERT INTO nodes(id,session_id,parent_id,kind,actor,payload,created_at) VALUES('n_child','s_fixture','n_root','checkpoint','unix:1000','{}',2)",
            [],
        )
        .unwrap();
        let inherited: String = c
            .query_row(
                "SELECT requester_user_id FROM context_derivations WHERE node_id='n_child' AND grant_id='release_fixture'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(inherited, "usr_fixture");
    }

    #[test]
    fn v15_migration_fails_closed_on_ambiguous_active_device_key() {
        let mut c = v14_connection();
        c.execute(
            "INSERT INTO users(user_id,realm_id,status,display_json,security_epoch,created_at) VALUES('usr_a','local','active','{}',1,1),('usr_b','local','active','{}',1,2)",
            [],
        )
        .unwrap();
        let key = "11".repeat(32);
        c.execute(
            "INSERT INTO user_devices(device_id,user_id,device_kind,public_key,status,capabilities_json,security_epoch,registered_at) VALUES('d_a','usr_a','native',?1,'active','{}',1,1),('d_b','usr_b','native',?1,'active','{}',1,2)",
            [&key],
        )
        .unwrap();
        assert!(matches!(
            migrate_identity_continuity(&mut c),
            Err(Error::Storage(message)) if message.contains("duplicate active device public keys")
        ));
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            14
        );
    }
}

#[cfg(test)]
mod phase31_migration_regressions {
    use super::*;

    fn v15_connection() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
            .unwrap();
        for schema in [
            SCHEMA,
            CONTEXT_SCHEMA,
            DURABLE_RUNTIME_SCHEMA,
            DOMAIN_WORKSPACE_SCHEMA,
            PEER_REMOTE_SESSION_SCHEMA,
            FLEET_OPERATION_SCHEMA,
            FEDERATION_LEASE_SCHEMA,
            SEMANTIC_SYNC_SCHEMA,
            REMOTE_SESSION_EXECUTION_SCHEMA,
            SEMANTIC_MATERIALIZATION_SCHEMA,
            DOMAIN_AUTHORITY_SCHEMA,
            DOMAIN_AUTHORITY_REPLICA_SCHEMA,
            WORKSPACE_WRITER_SCHEMA,
            WORKSPACE_REPLICA_SCHEMA,
        ] {
            c.execute_batch(schema).unwrap();
        }
        migrate_identity_continuity(&mut c).unwrap();
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            15
        );
        c
    }

    fn add_user(c: &Connection) {
        c.execute("INSERT INTO users(user_id,realm_id,status,display_json,security_epoch,created_at) VALUES('usr_phase31','local','active','{}',1,1)",[]).unwrap();
    }

    #[test]
    fn v15_auth_and_provider_metadata_upgrade_fail_closed_to_v16() {
        let mut c = v15_connection();
        add_user(&c);
        c.execute("INSERT INTO auth_sessions(session_id,user_id,credential_id,auth_method,refresh_token_hash,rotation_family_id,issued_at,expires_at,last_seen_at,revoked_at,security_epoch_at_issue,client_json) VALUES('auth_legacy','usr_phase31',NULL,'unix','aa','fam_legacy',10,999,NULL,NULL,1,'{}')",[]).unwrap();
        c.execute("INSERT INTO provider_accounts(provider_account_id,owner_user_id,organization_id,provider_kind,account_owner,payer,credential_custody,executor_id,allowed_models_json,policy_json,status,secret_ref,secret_version,created_at,rotated_at,revoked_at) VALUES('pa_active',NULL,NULL,'openai','server:local','team','server_secret','local','[\"fixture\"]','{}','active','legacy-ref',NULL,10,NULL,NULL)",[]).unwrap();
        c.execute("INSERT INTO provider_accounts(provider_account_id,owner_user_id,organization_id,provider_kind,account_owner,payer,credential_custody,executor_id,allowed_models_json,policy_json,status,secret_ref,secret_version,created_at,rotated_at,revoked_at) VALUES('pa_revoked',NULL,NULL,'openai','server:local','team','server_secret','local','[\"fixture\"]','{}','revoked','legacy-ref-2',0,11,NULL,12)",[]).unwrap();

        migrate_auth_secret_store(&mut c).unwrap();
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            16
        );
        let revoked_at: Option<i64> = c
            .query_row(
                "SELECT revoked_at FROM auth_sessions WHERE session_id='auth_legacy'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(revoked_at, Some(10));
        let active:(String,u64)=c.query_row("SELECT status,secret_version FROM provider_accounts WHERE provider_account_id='pa_active'",[],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        assert_eq!(active, ("unavailable".into(), 1));
        let revoked:(String,u64)=c.query_row("SELECT status,secret_version FROM provider_accounts WHERE provider_account_id='pa_revoked'",[],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        assert_eq!(revoked, ("revoked".into(), 1));
        let mut q=c.prepare("SELECT provider_account_id,status FROM provider_secret_versions ORDER BY provider_account_id").unwrap();
        let statuses = q
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(
            statuses,
            vec![
                ("pa_active".into(), "unavailable".into()),
                ("pa_revoked".into(), "revoked".into())
            ]
        );
    }

    #[test]
    fn v16_migration_refuses_ambiguous_refresh_hashes() {
        let mut c = v15_connection();
        add_user(&c);
        for (sid, fam) in [("auth_a", "fam_a"), ("auth_b", "fam_b")] {
            c.execute("INSERT INTO auth_sessions(session_id,user_id,credential_id,auth_method,refresh_token_hash,rotation_family_id,issued_at,expires_at,last_seen_at,revoked_at,security_epoch_at_issue,client_json) VALUES(?1,'usr_phase31',NULL,'unix','duplicate-hash',?2,10,999,NULL,NULL,1,'{}')",params![sid,fam]).unwrap();
        }
        assert!(
            matches!(migrate_auth_secret_store(&mut c),Err(Error::Storage(message)) if message.contains("duplicate refresh-token hashes"))
        );
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            15
        );
    }

    #[test]
    fn v16_migration_refuses_ambiguous_legacy_secret_refs() {
        let mut c = v15_connection();
        add_user(&c);
        for id in ["pa_a", "pa_b"] {
            c.execute("INSERT INTO provider_accounts(provider_account_id,owner_user_id,organization_id,provider_kind,account_owner,payer,credential_custody,executor_id,allowed_models_json,policy_json,status,secret_ref,secret_version,created_at,rotated_at,revoked_at) VALUES(?1,NULL,NULL,'openai','server:local','team','server_secret','local','[\"fixture\"]','{}','active','duplicate-ref',NULL,10,NULL,NULL)",[id]).unwrap();
        }
        assert!(
            matches!(migrate_auth_secret_store(&mut c),Err(Error::Storage(message)) if message.contains("duplicate provider secret refs"))
        );
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            15
        );
    }
}

#[cfg(test)]
mod phase32_migration_regressions {
    use super::*;

    fn v16_connection() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
            .unwrap();
        for schema in [
            SCHEMA,
            CONTEXT_SCHEMA,
            DURABLE_RUNTIME_SCHEMA,
            DOMAIN_WORKSPACE_SCHEMA,
            PEER_REMOTE_SESSION_SCHEMA,
            FLEET_OPERATION_SCHEMA,
            FEDERATION_LEASE_SCHEMA,
            SEMANTIC_SYNC_SCHEMA,
            REMOTE_SESSION_EXECUTION_SCHEMA,
            SEMANTIC_MATERIALIZATION_SCHEMA,
            DOMAIN_AUTHORITY_SCHEMA,
            DOMAIN_AUTHORITY_REPLICA_SCHEMA,
            WORKSPACE_WRITER_SCHEMA,
            WORKSPACE_REPLICA_SCHEMA,
        ] {
            c.execute_batch(schema).unwrap();
        }
        migrate_identity_continuity(&mut c).unwrap();
        migrate_auth_secret_store(&mut c).unwrap();
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            16
        );
        c
    }

    #[test]
    fn v16_manual_oidc_metadata_does_not_gain_login_authority_on_v17_upgrade() {
        let mut c = v16_connection();
        c.execute(
            "INSERT INTO users(user_id,realm_id,status,display_json,security_epoch,created_at) VALUES('usr_oidc_legacy','local','active','{}',1,1)",
            [],
        )
        .unwrap();
        c.execute(
            "INSERT INTO user_identities(identity_id,user_id,kind,provider_id,issuer,subject,external_key,verified_at,status) VALUES('ident_oidc_legacy','usr_oidc_legacy','oidc','legacy','https://issuer.example.invalid','subject','oidc:legacy',1,'active')",
            [],
        )
        .unwrap();
        c.execute(
            "INSERT INTO auth_token_families(family_id,user_id,credential_id,portable_binding_id,auth_method,status,current_session_id,security_epoch_at_issue,created_at,expires_at,client_json) VALUES('family_legacy','usr_oidc_legacy',NULL,NULL,'unix','active',NULL,1,1,999,'{}')",
            [],
        )
        .unwrap();

        migrate_oidc_oauth(&mut c).unwrap();
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            17
        );
        let login_verified: Option<i64> = c
            .query_row(
                "SELECT login_verified_at FROM user_identities WHERE identity_id='ident_oidc_legacy'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(login_verified.is_none());
        let oidc_family: Option<String> = c
            .query_row(
                "SELECT oidc_identity_id FROM auth_token_families WHERE family_id='family_legacy'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(oidc_family.is_none());
        for table in [
            "oidc_providers",
            "oidc_provider_secret_versions",
            "oauth_connector_accounts",
            "oauth_connector_client_secret_versions",
            "oauth_connector_token_versions",
        ] {
            let exists: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}");
        }
    }
}

#[cfg(test)]
mod phase33_migration_regressions {
    use super::*;

    fn v17_connection() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
            .unwrap();
        for schema in [
            SCHEMA,
            CONTEXT_SCHEMA,
            DURABLE_RUNTIME_SCHEMA,
            DOMAIN_WORKSPACE_SCHEMA,
            PEER_REMOTE_SESSION_SCHEMA,
            FLEET_OPERATION_SCHEMA,
            FEDERATION_LEASE_SCHEMA,
            SEMANTIC_SYNC_SCHEMA,
            REMOTE_SESSION_EXECUTION_SCHEMA,
            SEMANTIC_MATERIALIZATION_SCHEMA,
            DOMAIN_AUTHORITY_SCHEMA,
            DOMAIN_AUTHORITY_REPLICA_SCHEMA,
            WORKSPACE_WRITER_SCHEMA,
            WORKSPACE_REPLICA_SCHEMA,
        ] {
            c.execute_batch(schema).unwrap();
        }
        migrate_identity_continuity(&mut c).unwrap();
        migrate_auth_secret_store(&mut c).unwrap();
        migrate_oidc_oauth(&mut c).unwrap();
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            17
        );
        c
    }

    #[test]
    fn v17_context_survives_v18_materialized_context_upgrade() {
        let mut c = v17_connection();
        c.execute(
            "INSERT INTO users(user_id,realm_id,status,display_json,security_epoch,created_at) VALUES('usr_phase33','local','active','{}',1,1)",
            [],
        )
        .unwrap();
        c.execute(
            "INSERT INTO user_identities(identity_id,user_id,kind,external_key,verified_at,status) VALUES('ident_phase33','usr_phase33','legacy_principal','unix:1000',1,'active')",
            [],
        )
        .unwrap();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let machine_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='local_machine_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let domain = "dom_phase33".to_owned();
        c.execute(
            "INSERT INTO domains(domain_id,authority_store_id,name,legacy_realm,status,created_at,updated_at) VALUES(?1,?2,'Phase33','local','active',1,1)",
            params![domain,store_id],
        )
        .unwrap();
        c.execute(
            "INSERT INTO domain_memberships(domain_id,user_id,role,status,joined_at) VALUES(?1,'usr_phase33','owner','active',1)",
            [&domain],
        )
        .unwrap();
        let workspace = "ws_phase33".to_owned();
        c.execute(
            "INSERT INTO workspaces(workspace_id,domain_id,name,kind,origin_kind,host_machine_id,created_by_user_id,created_at,updated_at) VALUES(?1,?2,'local','hosted','builtin_local',?3,'usr_phase33',1,1)",
            params![workspace,domain,machine_id],
        )
        .unwrap();
        {
            let tx = c.transaction().unwrap();
            tx.execute(
                "INSERT INTO sessions(id,owner,title,binding_json,root_key,root_node,next_turn,import_review_needed,created_at,updated_at,owner_user_id,workspace_id) VALUES('s_phase33','unix:1000','fixture','{}','rk','n_phase33',1,0,1,1,'usr_phase33',?1)",
                [&workspace],
            )
            .unwrap();
            tx.execute(
                "INSERT INTO nodes(id,session_id,parent_id,kind,actor,payload,created_at) VALUES('n_phase33','s_phase33',NULL,'root','unix:1000','{}',1)",
                [],
            )
            .unwrap();
            tx.execute(
                "INSERT INTO branches(id,session_id,name,head,revision,created_at) VALUES('b_phase33','s_phase33','main','n_phase33',1,1)",
                [],
            )
            .unwrap();
            tx.execute(
                "INSERT INTO context_artifacts(id,owner,plan_id,operation_id,body,created_at,owner_user_id) VALUES('ca_phase33','unix:1000',NULL,NULL,'{}',1,'usr_phase33')",
                [],
            )
            .unwrap();
            tx.commit().unwrap();
        }

        migrate_materialized_context(&mut c).unwrap();
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            18
        );
        let artifact: String = c
            .query_row(
                "SELECT id FROM context_artifacts WHERE id='ca_phase33'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(artifact, "ca_phase33");
        for table in [
            "materialized_context_projections",
            "context_artifact_materialized_facts",
            "node_materialized_facts",
        ] {
            let exists: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}");
        }
    }
}

#[cfg(test)]
mod phase34_migration_regressions {
    use super::*;

    fn v18_connection() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
            .unwrap();
        for schema in [
            SCHEMA,
            CONTEXT_SCHEMA,
            DURABLE_RUNTIME_SCHEMA,
            DOMAIN_WORKSPACE_SCHEMA,
            PEER_REMOTE_SESSION_SCHEMA,
            FLEET_OPERATION_SCHEMA,
            FEDERATION_LEASE_SCHEMA,
            SEMANTIC_SYNC_SCHEMA,
            REMOTE_SESSION_EXECUTION_SCHEMA,
            SEMANTIC_MATERIALIZATION_SCHEMA,
            DOMAIN_AUTHORITY_SCHEMA,
            DOMAIN_AUTHORITY_REPLICA_SCHEMA,
            WORKSPACE_WRITER_SCHEMA,
            WORKSPACE_REPLICA_SCHEMA,
        ] {
            c.execute_batch(schema).unwrap();
        }
        migrate_identity_continuity(&mut c).unwrap();
        migrate_auth_secret_store(&mut c).unwrap();
        migrate_oidc_oauth(&mut c).unwrap();
        migrate_materialized_context(&mut c).unwrap();
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            18
        );
        c
    }

    #[test]
    fn v18_upgrades_to_generation_fenced_v19_without_rewriting_store_identity() {
        let mut c = v18_connection();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let restore_generation: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        migrate_sqlite_coordination(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            19
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            store_id
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            restore_generation
        );
        assert_eq!(
            c.query_row(
                "SELECT schema_epoch FROM schema_meta WHERE singleton=1",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            19
        );
        for table in [
            "local_process_incarnations",
            "local_coordination_leases",
            "local_maintenance_lease",
            "local_coordination_events",
        ] {
            let exists: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}");
        }
    }

    #[test]
    fn v19_migration_refuses_live_phase12_placeholder_authority() {
        let mut c = v18_connection();
        c.execute(
            "INSERT INTO client_runtimes(client_id,principal,process_kind,generation,started_at,last_seen_at,stopped_at)
             VALUES('legacy-live','unix:1000','prototype',1,1,1,NULL)",
            [],
        )
        .unwrap();
        assert!(matches!(
            migrate_sqlite_coordination(&mut c),
            Err(Error::Storage(message)) if message.contains("active legacy coordination rows")
        ));
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            18
        );
    }
}
#[cfg(test)]
mod phase35_migration_regressions {
    use super::*;

    fn v19_connection() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
            .unwrap();
        for schema in [
            SCHEMA,
            CONTEXT_SCHEMA,
            DURABLE_RUNTIME_SCHEMA,
            DOMAIN_WORKSPACE_SCHEMA,
            PEER_REMOTE_SESSION_SCHEMA,
            FLEET_OPERATION_SCHEMA,
            FEDERATION_LEASE_SCHEMA,
            SEMANTIC_SYNC_SCHEMA,
            REMOTE_SESSION_EXECUTION_SCHEMA,
            SEMANTIC_MATERIALIZATION_SCHEMA,
            DOMAIN_AUTHORITY_SCHEMA,
            DOMAIN_AUTHORITY_REPLICA_SCHEMA,
            WORKSPACE_WRITER_SCHEMA,
            WORKSPACE_REPLICA_SCHEMA,
        ] {
            c.execute_batch(schema).unwrap();
        }
        migrate_identity_continuity(&mut c).unwrap();
        migrate_auth_secret_store(&mut c).unwrap();
        migrate_oidc_oauth(&mut c).unwrap();
        migrate_materialized_context(&mut c).unwrap();
        migrate_sqlite_coordination(&mut c).unwrap();
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            19
        );
        c
    }

    #[test]
    fn v19_upgrades_to_v20_with_run_operation_and_web_process_provenance() {
        let mut c = v19_connection();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let restore_generation: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        migrate_trusted_local_direct(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            20
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            store_id
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            restore_generation
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='coordination_schema'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            "2"
        );
        for (table, column) in [
            ("runs", "owner_process_id"),
            ("runs", "owner_store_generation"),
            ("context_operations", "owner_process_id"),
            ("context_operations", "owner_store_generation"),
            ("web_requests", "owner_process_id"),
            ("web_requests", "owner_store_generation"),
        ] {
            let exists: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name=?2)",
                    params![table, column],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}.{column}");
        }
    }

    #[test]
    fn v20_upgrades_to_v21_with_shared_draft_tables_without_rewriting_store_identity() {
        let mut c = v19_connection();
        migrate_trusted_local_direct(&mut c).unwrap();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let restore_generation: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        migrate_multiplayer_drafts(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            21
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='schema_epoch'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            "21"
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            store_id
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            restore_generation
        );
        for table in [
            "session_draft_policies",
            "session_draft_grants",
            "shared_drafts",
            "shared_draft_updates",
            "shared_draft_submissions",
        ] {
            let exists: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}");
        }
    }

    #[test]
    fn legacy_v22_missing_coordination_columns_repairs_to_v23() {
        let mut c = v19_connection();
        migrate_trusted_local_direct(&mut c).unwrap();
        migrate_multiplayer_drafts(&mut c).unwrap();
        migrate_pipelines(&mut c).unwrap();

        for (index, table) in [
            ("runs_by_local_process", "runs"),
            ("context_operations_by_local_process", "context_operations"),
            ("web_requests_by_local_process", "web_requests"),
        ] {
            c.execute_batch(&format!(
                "DROP INDEX {index};
                 ALTER TABLE {table} DROP COLUMN owner_process_id;
                 ALTER TABLE {table} DROP COLUMN owner_store_generation;"
            ))
            .unwrap();
        }
        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            22
        );
        assert!(!table_has_column(&c, "context_operations", "owner_process_id").unwrap());

        migrate_coordination_shape_repair(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            23
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='schema_epoch'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            "23"
        );
        for table in ["runs", "context_operations", "web_requests"] {
            assert!(table_has_column(&c, table, "owner_process_id").unwrap());
            assert!(table_has_column(&c, table, "owner_store_generation").unwrap());
        }
        c.execute(
            "INSERT INTO local_process_incarnations(
                process_id,store_id,store_generation,process_nonce,process_kind,os_pid,state,
                started_at,last_seen_at,lease_expires_at)
             SELECT 'repair-proc',value,1,'nonce','owner_lock',1,'active',1,1,NULL
             FROM store_meta WHERE key='store_id'",
            [],
        )
        .unwrap();
        c.execute(
            "UPDATE context_operations
             SET owner_process_id='repair-proc',owner_store_generation=1
             WHERE state='started'",
            [],
        )
        .unwrap();
    }

    #[test]
    fn v23_upgrades_to_v24_with_routing_tables_without_rewriting_store_identity() {
        let mut c = v19_connection();
        migrate_trusted_local_direct(&mut c).unwrap();
        migrate_multiplayer_drafts(&mut c).unwrap();
        migrate_pipelines(&mut c).unwrap();
        migrate_coordination_shape_repair(&mut c).unwrap();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let restore_generation: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        migrate_routing_affinity(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            24
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='schema_epoch'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            "24"
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            store_id
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            restore_generation
        );
        for table in [
            "routing_strategies",
            "routing_strategy_revisions",
            "routing_bindings",
            "routing_operations",
            "routing_attempts",
            "routing_affinities",
        ] {
            let exists: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}");
        }
        for trigger in [
            "routing_strategy_revisions_immutable_update",
            "routing_strategy_revisions_immutable_delete",
        ] {
            let exists: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='trigger' AND name=?1)",
                    [trigger],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {trigger}");
        }
    }

    #[test]
    fn v24_upgrades_to_v25_with_subagent_relations_without_rewriting_store_identity() {
        let mut c = v19_connection();
        migrate_trusted_local_direct(&mut c).unwrap();
        migrate_multiplayer_drafts(&mut c).unwrap();
        migrate_pipelines(&mut c).unwrap();
        migrate_coordination_shape_repair(&mut c).unwrap();
        migrate_routing_affinity(&mut c).unwrap();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let restore_generation: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        migrate_subagents(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            25
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='schema_epoch'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            "25"
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            store_id
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            restore_generation
        );
        let exists: bool = c
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='subagent_sessions')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(exists);
    }

    #[test]
    fn v25_upgrades_to_v26_with_subagent_execution_bindings_without_rewriting_store_identity() {
        let mut c = v19_connection();
        migrate_trusted_local_direct(&mut c).unwrap();
        migrate_multiplayer_drafts(&mut c).unwrap();
        migrate_pipelines(&mut c).unwrap();
        migrate_coordination_shape_repair(&mut c).unwrap();
        migrate_routing_affinity(&mut c).unwrap();
        migrate_subagents(&mut c).unwrap();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let restore_generation: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        migrate_subagent_execution_bindings(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            26
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='schema_epoch'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            "26"
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            store_id
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            restore_generation
        );
        let exists: bool = c
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='subagent_execution_bindings')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(exists);
    }

    #[test]
    fn v26_upgrades_to_v27_with_delegation_budgets_without_rewriting_store_identity() {
        let mut c = v19_connection();
        migrate_trusted_local_direct(&mut c).unwrap();
        migrate_multiplayer_drafts(&mut c).unwrap();
        migrate_pipelines(&mut c).unwrap();
        migrate_coordination_shape_repair(&mut c).unwrap();
        migrate_routing_affinity(&mut c).unwrap();
        migrate_subagents(&mut c).unwrap();
        migrate_subagent_execution_bindings(&mut c).unwrap();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let restore_generation: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        migrate_delegation_budgets(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            27
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='schema_epoch'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "27"
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            store_id
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            restore_generation
        );
        for table in [
            "delegation_roots",
            "delegation_child_allocations",
            "delegation_model_attempts",
        ] {
            let exists: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}");
        }
    }

    #[test]
    fn v27_upgrades_to_v28_with_recursive_depth_defaults_without_rewriting_store_identity() {
        let mut c = v19_connection();
        migrate_trusted_local_direct(&mut c).unwrap();
        migrate_multiplayer_drafts(&mut c).unwrap();
        migrate_pipelines(&mut c).unwrap();
        migrate_coordination_shape_repair(&mut c).unwrap();
        migrate_routing_affinity(&mut c).unwrap();
        migrate_subagents(&mut c).unwrap();
        migrate_subagent_execution_bindings(&mut c).unwrap();
        migrate_delegation_budgets(&mut c).unwrap();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let restore_generation: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        migrate_recursive_subagents(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            28
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='schema_epoch'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "28"
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            store_id
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            restore_generation
        );
        for (table, column) in [
            ("delegation_roots", "recursive_max_depth"),
            ("delegation_child_allocations", "recursive_depth"),
            ("delegation_child_allocations", "parent_allocation_id"),
            ("subagent_sessions", "recursive_depth"),
        ] {
            let exists: bool = c
                .query_row(
                    &format!(
                        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('{table}') WHERE name=?1)"
                    ),
                    [column],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}.{column}");
        }
    }

    #[test]
    fn v28_upgrades_to_v29_with_child_routing_defaults_without_rewriting_store_identity() {
        let mut c = v19_connection();
        migrate_trusted_local_direct(&mut c).unwrap();
        migrate_multiplayer_drafts(&mut c).unwrap();
        migrate_pipelines(&mut c).unwrap();
        migrate_coordination_shape_repair(&mut c).unwrap();
        migrate_routing_affinity(&mut c).unwrap();
        migrate_subagents(&mut c).unwrap();
        migrate_subagent_execution_bindings(&mut c).unwrap();
        migrate_delegation_budgets(&mut c).unwrap();
        migrate_recursive_subagents(&mut c).unwrap();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let restore_generation: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        migrate_child_routing(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            29
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='schema_epoch'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            "29"
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            store_id
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            restore_generation
        );
        for (table, column) in [
            ("delegation_roots", "child_routing_revision_id"),
            ("delegation_child_allocations", "routing_operation_id"),
            ("delegation_child_allocations", "routing_target_id"),
            ("delegation_child_allocations", "routing_selection_source"),
            ("delegation_child_allocations", "selected_identity_json"),
            ("delegation_child_allocations", "routing_bound_at"),
        ] {
            let exists: bool = c
                .query_row(
                    &format!(
                        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('{table}') WHERE name=?1)"
                    ),
                    [column],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}.{column}");
        }
        let attempts: bool = c
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='delegation_routing_attempts')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(attempts);
        let routed_roots: i64 = c
            .query_row(
                "SELECT count(*) FROM delegation_roots WHERE child_routing_revision_id IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(routed_roots, 0);
    }

    #[test]
    fn v29_upgrades_to_v30_with_team_topology_without_rewriting_store_identity() {
        let mut c = v19_connection();
        migrate_trusted_local_direct(&mut c).unwrap();
        migrate_multiplayer_drafts(&mut c).unwrap();
        migrate_pipelines(&mut c).unwrap();
        migrate_coordination_shape_repair(&mut c).unwrap();
        migrate_routing_affinity(&mut c).unwrap();
        migrate_subagents(&mut c).unwrap();
        migrate_subagent_execution_bindings(&mut c).unwrap();
        migrate_delegation_budgets(&mut c).unwrap();
        migrate_recursive_subagents(&mut c).unwrap();
        migrate_child_routing(&mut c).unwrap();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let restore_generation: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        migrate_team_topology(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            30
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='schema_epoch'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            "30"
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            store_id
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            restore_generation
        );
        for table in [
            "team_templates",
            "team_template_revisions",
            "team_runs",
            "team_run_members",
            "team_join_receipts",
        ] {
            let exists: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}");
        }
    }

    #[test]
    fn v30_upgrades_to_v31_with_planner_dags_without_rewriting_store_identity() {
        let mut c = v19_connection();
        migrate_trusted_local_direct(&mut c).unwrap();
        migrate_multiplayer_drafts(&mut c).unwrap();
        migrate_pipelines(&mut c).unwrap();
        migrate_coordination_shape_repair(&mut c).unwrap();
        migrate_routing_affinity(&mut c).unwrap();
        migrate_subagents(&mut c).unwrap();
        migrate_subagent_execution_bindings(&mut c).unwrap();
        migrate_delegation_budgets(&mut c).unwrap();
        migrate_recursive_subagents(&mut c).unwrap();
        migrate_child_routing(&mut c).unwrap();
        migrate_team_topology(&mut c).unwrap();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let restore_generation: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        migrate_planner_dags(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            31
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='schema_epoch'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            "31"
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            store_id
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            restore_generation
        );
        let planner_pin: bool = c
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('delegation_roots') WHERE name='planner_routing_revision_id')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(planner_pin);
        for table in [
            "planner_operations",
            "planner_task_runs",
            "planner_join_receipts",
        ] {
            let exists: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}");
        }
        let planner_rows: i64 = c
            .query_row("SELECT count(*) FROM planner_operations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(planner_rows, 0);
    }

    #[test]
    fn v31_upgrades_to_v32_with_guardian_reviews_without_rewriting_store_identity() {
        let mut c = v19_connection();
        migrate_trusted_local_direct(&mut c).unwrap();
        migrate_multiplayer_drafts(&mut c).unwrap();
        migrate_pipelines(&mut c).unwrap();
        migrate_coordination_shape_repair(&mut c).unwrap();
        migrate_routing_affinity(&mut c).unwrap();
        migrate_subagents(&mut c).unwrap();
        migrate_subagent_execution_bindings(&mut c).unwrap();
        migrate_delegation_budgets(&mut c).unwrap();
        migrate_recursive_subagents(&mut c).unwrap();
        migrate_child_routing(&mut c).unwrap();
        migrate_team_topology(&mut c).unwrap();
        migrate_planner_dags(&mut c).unwrap();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let restore_generation: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        migrate_guardian_reviews(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            32
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='schema_epoch'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            "32"
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            store_id
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            restore_generation
        );
        let guardian_pin: bool = c
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('delegation_roots') WHERE name='guardian_routing_revision_id')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(guardian_pin);
        for table in [
            "review_operations",
            "review_human_approvals",
            "review_release_receipts",
        ] {
            let exists: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}");
        }
    }

    #[test]
    fn v21_upgrades_to_v22_with_pipeline_tables_without_rewriting_store_identity() {
        let mut c = v19_connection();
        migrate_trusted_local_direct(&mut c).unwrap();
        migrate_multiplayer_drafts(&mut c).unwrap();
        let store_id: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let restore_generation: String = c
            .query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        migrate_pipelines(&mut c).unwrap();

        assert_eq!(
            c.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            22
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='schema_epoch'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            "22"
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='store_id'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            store_id
        );
        assert_eq!(
            c.query_row(
                "SELECT value FROM store_meta WHERE key='restore_generation'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            restore_generation
        );
        for table in [
            "pipelines",
            "pipeline_revisions",
            "pipeline_bindings",
            "pipeline_runs",
            "pipeline_step_attempts",
            "pipeline_approvals",
        ] {
            let exists: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {table}");
        }
        for trigger in [
            "pipeline_revisions_immutable_update",
            "pipeline_revisions_immutable_delete",
        ] {
            let exists: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='trigger' AND name=?1)",
                    [trigger],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(exists, "missing {trigger}");
        }
    }
}

fn import_portable_session(
    store: &SessionStore,
    owner: &PrincipalId,
    document: aw_store_api::PortableSession,
    binding: SessionBinding,
) -> Result<(
    SessionInfo,
    BranchInfo,
    Arc<dyn aw_store_api::SessionCursor>,
)> {
    if document.version != 1
        || document.title.trim().is_empty()
        || document.title.len() > 160
        || !document.history.context_blocks.is_empty()
    {
        return Err(Error::Config(
            "portable session is unsupported/oversized or contains context artifacts that require aw-tree import".into(),
        ));
    }
    validate_binding(&binding)?;
    Conversation::validate_history(&binding.system_prompt, &document.history)?;
    for turn in &document.history.turns {
        types::validate_turn(turn)?;
    }

    let mut c = store.connection()?;
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let (session, mut branch) = create_in(&tx, owner, &document.title, &binding)?;
    let mut head = session.root_node.clone();

    if let Some(summary) = &document.history.summary {
        let checkpoint = id("n")?;
        insert_node(
            &tx,
            &session.id,
            &checkpoint,
            Some(&head),
            "checkpoint",
            owner,
            serde_json::json!({"summary":summary}),
        )?;
        head = checkpoint;
    }

    for turn in &document.history.turns {
        let actor = turn.actor.as_ref().unwrap_or(owner);
        let prompt = id("n")?;
        insert_node(
            &tx,
            &session.id,
            &prompt,
            Some(&head),
            "prompt",
            actor,
            serde_json::json!({
                "turn_id": turn.id,
                "prompt": turn.prompt,
                "imported_unverified": true
            }),
        )?;
        let result = id("n")?;
        insert_node(
            &tx,
            &session.id,
            &result,
            Some(&prompt),
            "turn",
            actor,
            serde_json::to_value(turn).map_err(|_| Error::Storage("invalid portable turn"))?,
        )?;
        head = result;
    }

    let revision = u64::try_from(document.history.turns.len())
        .map_err(|_| Error::Limit("portable session turn count"))?
        .saturating_add(u64::from(document.history.summary.is_some()));
    db(tx.execute(
        "UPDATE branches SET head=?1,revision=?2 WHERE id=?3 AND session_id=?4",
        params![head, revision, branch.id, session.id],
    ))?;
    db(tx.execute(
        "UPDATE sessions SET next_turn=?1,import_review_needed=1,updated_at=?2 WHERE id=?3",
        params![document.history.next_turn_id, now(), session.id],
    ))?;
    audit(
        &tx,
        &session.id,
        owner,
        "session.imported",
        serde_json::json!({
            "format":"portable",
            "source_backend": document.source.backend,
            "source_session": document.source.session_id,
            "source_branch": document.source.branch_id,
            "parent_session": document.source.parent_session
        }),
    )?;
    db(tx.commit())?;
    drop(c);

    let session = store.session(owner, &session.id)?;
    {
        let connection = store.connection()?;
        branch = branch_in(&connection, &session.id, &branch.id)?;
    }
    let (_, handle) = store.activate(owner, &session.id, &branch.id)?;
    Ok((session, branch, Arc::new(handle)))
}

#[cfg(test)]
mod phase5_agent_binding_regressions {
    use super::*;
    use aw_store_api::SessionBackend as _;

    fn binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/tmp"),
            tool_root: PathBuf::from("/tmp"),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    #[test]
    fn project_root_agent_is_bound_once_and_never_reassigned_to_later_sessions() {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("internal:fixture:a0-owner").unwrap();
        let (first, first_branch) = store.create(&owner, "first", binding()).unwrap();
        let (second, second_branch) = store.create(&owner, "second", binding()).unwrap();

        let first_binding = store
            .agent_binding(&owner, &first.id, &first_branch.id)
            .unwrap();
        let second_binding = store
            .agent_binding(&owner, &second.id, &second_branch.id)
            .unwrap();
        assert!(first_binding.is_root_agent());
        assert_eq!(first_binding.agent_handle, "0");
        assert!(!second_binding.is_root_agent());
        assert_ne!(second_binding.agent_handle, "0");

        let fork = store
            .fork(&owner, &first.id, "secondary", &first_branch.head)
            .unwrap();
        let fork_binding = store.agent_binding(&owner, &first.id, &fork.id).unwrap();
        assert!(
            !fork_binding.is_root_agent(),
            "another branch in the root Session must not alias a:0"
        );

        let root_rev = store
            .agent_public_revision(&owner, &first.id, &first_branch.id)
            .unwrap();
        let fork_rev = store
            .agent_public_revision(&owner, &first.id, &fork.id)
            .unwrap();
        store
            .set_title(&owner, &first.id, "legacy Session title")
            .unwrap();
        assert_eq!(
            store
                .agent_public_revision(&owner, &first.id, &first_branch.id)
                .unwrap(),
            root_rev,
            "Session metadata cannot define root Agent revision after v38"
        );
        assert_eq!(
            store
                .agent_public_revision(&owner, &first.id, &fork.id)
                .unwrap(),
            fork_rev,
            "Session metadata cannot fan out an Agent revision"
        );
        assert_eq!(
            store
                .set_agent_title(&owner, &first.id, &fork.id, fork_rev, "fork Agent title")
                .unwrap(),
            fork_rev + 1
        );
        assert_eq!(
            store
                .agent_public_revision(&owner, &first.id, &first_branch.id)
                .unwrap(),
            root_rev,
            "exact Agent title edit cannot change a sibling Agent"
        );

        store.set_session_archived(&owner, &first.id, true).unwrap();
        let second_after_archive = store
            .agent_binding(&owner, &second.id, &second_branch.id)
            .unwrap();
        assert_eq!(
            second_after_archive.agent_handle, second_binding.agent_handle,
            "retiring/hiding the original Session cannot sequentially reassign a:0"
        );
        assert_ne!(second_after_archive.agent_handle, "0");

        let root_after_archive = store
            .agent_binding(&owner, &first.id, &first_branch.id)
            .unwrap();
        assert_eq!(root_after_archive.agent_handle, "0");
    }

    #[test]
    fn v37_agent_owner_migration_seeds_exact_revision_title_and_direct_access() {
        let temp = crate::harness_binding::tests::PrivateTemp::new();
        let store = SessionStore::open(&temp.0).unwrap();
        let owner = PrincipalId::new("internal:fixture:v38-owner").unwrap();
        let member = PrincipalId::new("internal:fixture:v38-member").unwrap();
        let (session, branch) = store.create(&owner, "before cutover", binding()).unwrap();
        let fork = store
            .fork(&owner, &session.id, "fork", &branch.head)
            .unwrap();
        store
            .set_session_participation(
                &owner,
                &session.id,
                &member,
                SessionParticipationPermissions {
                    view: true,
                    control: true,
                    ..Default::default()
                },
            )
            .unwrap();
        store
            .set_title(&owner, &session.id, "legacy title")
            .unwrap();

        let mut c = store.connection().unwrap();
        let legacy_revision: u64 = c
            .query_row(
                "SELECT COALESCE(MAX(seq),0)+1 FROM audit WHERE session_id=?1",
                [&session.id],
                |row| row.get(0),
            )
            .unwrap();
        c.execute_batch(
            "DROP TABLE agent_acl_current;
             DROP TABLE agent_state_current;
             UPDATE store_meta SET value='37' WHERE key='schema_epoch';
             UPDATE schema_meta
                SET schema_epoch=37,activation_epoch=37,migration_phase='ready'
                WHERE singleton=1;
             UPDATE migration_lease
                SET holder_client_id=NULL,current_epoch=37,target_epoch=NULL,lease_expires_at=NULL
                WHERE singleton=1;
             PRAGMA user_version=37;",
        )
        .unwrap();

        // A second connection sees v37 throughout the seed, but cannot write it.
        let legacy = Connection::open(temp.0.join("sessions.sqlite3")).unwrap();
        legacy.busy_timeout(Duration::ZERO).unwrap();
        let version = || {
            legacy
                .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap()
        };
        let tx = stage_agent_owner(&mut c).unwrap();
        assert_eq!(version(), 37);
        assert!(matches!(
            db(legacy.execute(
                "UPDATE sessions SET title='raced' WHERE id=?1",
                [&session.id]
            )),
            Err(Error::Conflict(SQLITE_BUSY))
        ));
        tx.rollback().unwrap();
        assert_eq!(version(), 37);
        stage_agent_owner(&mut c).unwrap().commit().unwrap();
        assert_eq!(version(), 38);
        assert_eq!(
            c.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            38
        );
        let rows: i64 = c
            .query_row("SELECT count(*) FROM agent_state_current", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(rows, 2);
        for branch_id in [&branch.id, &fork.id] {
            let (title, revision): (String, u64) = c
                .query_row(
                    "SELECT title,rev FROM agent_state_current
                     WHERE session_id=?1 AND branch_id=?2",
                    params![session.id, branch_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            assert_eq!(title, "legacy title");
            assert_eq!(revision, legacy_revision);
        }
        let member_user = user_for_principal(&c, &member).unwrap().unwrap();
        let seeded: Vec<(i64, i64, i64, i64)> = {
            let mut query = c
                .prepare(
                    "SELECT can_view,can_control,can_derive,can_share
                     FROM agent_acl_current
                     WHERE principal_kind='user' AND principal_handle=?1
                     ORDER BY branch_id",
                )
                .unwrap();
            query
                .query_map([member_user], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
        };
        assert_eq!(seeded, vec![(1, 1, 0, 0), (1, 1, 0, 0)]);
    }
}

impl aw_store_api::StoreBackend for SessionStore {
    fn descriptor(&self) -> aw_store_api::StoreDescriptor {
        use aw_store_api::{StoreCapabilities, StoreCapability as C, StoreDescriptor, StoreKind};
        StoreDescriptor {
            kind: StoreKind::Sqlite,
            name: "sqlite".into(),
            durable: true,
            capabilities: StoreCapabilities::new([
                C::Sessions,
                C::Branches,
                C::Forks,
                C::Journal,
                C::ArchiveImport,
                C::ArchiveExport,
                C::Checkpoints,
                C::ContextFlow,
                C::EffectRecovery,
                C::Coordination,
                C::MultiProcess,
                C::MultiUser,
                C::SharedProviderAccounts,
                C::Identity,
                C::DistributedResources,
                C::SemanticSync,
                C::BackupRestore,
                C::Migrations,
                C::PrivateStateAuthority,
            ]),
        }
    }
}

impl aw_store_api::SessionCursor for SessionHandle {
    fn session_id(&self) -> &str {
        SessionHandle::session_id(self)
    }

    fn branch(&self) -> Result<BranchInfo> {
        SessionHandle::branch(self)
    }

    fn view(&self) -> Result<SessionView> {
        SessionHandle::view(self)
    }

    fn journal(&self) -> Arc<dyn aw_agent_core::TurnJournal> {
        Arc::new(self.clone())
    }
}

impl aw_store_api::SessionBackend for SessionStore {
    fn create(
        &self,
        owner: &PrincipalId,
        title: &str,
        binding: SessionBinding,
    ) -> Result<(
        SessionInfo,
        BranchInfo,
        Arc<dyn aw_store_api::SessionCursor>,
    )> {
        let (session, branch) = SessionStore::create(self, owner, title, binding)?;
        let (_, handle) = SessionStore::activate(self, owner, &session.id, &branch.id)?;
        Ok((session, branch, Arc::new(handle)))
    }

    fn open(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<Arc<dyn aw_store_api::SessionCursor>> {
        let (_, handle) = SessionStore::activate(self, owner, session, branch)?;
        Ok(Arc::new(handle))
    }

    fn list(&self, owner: &PrincipalId) -> Result<Vec<SessionInfo>> {
        SessionStore::list(self, owner)
    }

    fn set_title(&self, owner: &PrincipalId, session: &str, title: &str) -> Result<SessionInfo> {
        SessionStore::set_title(self, owner, session, title)
    }

    fn branches(&self, owner: &PrincipalId, session: &str) -> Result<Vec<BranchInfo>> {
        SessionStore::branches(self, owner, session)
    }

    fn agent_binding(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<AgentBindingInfo> {
        let connection = self.connection()?;
        agent_binding_in(&connection, owner, session, branch)
    }

    fn agent_bindings(&self, owner: &PrincipalId) -> Result<Vec<AgentBindingInfo>> {
        let sessions = SessionStore::list(self, owner)?;
        let mut bindings = Vec::new();
        for session in sessions {
            for branch in SessionStore::branches(self, owner, &session.id)? {
                bindings.push({
                    let connection = self.connection()?;
                    agent_binding_in(&connection, owner, &session.id, &branch.id)?
                });
            }
        }
        bindings.sort_by(|a, b| {
            a.session_created_at
                .cmp(&b.session_created_at)
                .then_with(|| a.session_id.cmp(&b.session_id))
                .then_with(|| a.branch_created_at.cmp(&b.branch_created_at))
                .then_with(|| a.branch_id.cmp(&b.branch_id))
        });
        Ok(bindings)
    }

    fn fork(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
        name: &str,
    ) -> Result<Arc<dyn aw_store_api::SessionCursor>> {
        let current = {
            let connection = self.connection()?;
            branch_in(&connection, session, branch)?
        };
        let next = SessionStore::fork(self, owner, session, name, &current.head)?;
        let (_, handle) = SessionStore::activate(self, owner, session, &next.id)?;
        Ok(Arc::new(handle))
    }

    fn export_document(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<aw_store_api::PortableSession> {
        let (view, _) = self.activate(owner, session, branch)?;
        Ok(aw_store_api::PortableSession {
            version: 1,
            title: view.session.title,
            cwd: Some(view.session.binding.working_directory.clone()),
            source: aw_store_api::PortableSessionSource {
                backend: aw_store_api::StoreKind::Sqlite,
                session_id: view.session.id,
                branch_id: view.branch.id,
                parent_session: None,
            },
            history: view.history,
        })
    }

    fn import_document(
        &self,
        owner: &PrincipalId,
        document: aw_store_api::PortableSession,
        binding: SessionBinding,
    ) -> Result<(
        SessionInfo,
        BranchInfo,
        Arc<dyn aw_store_api::SessionCursor>,
    )> {
        import_portable_session(self, owner, document, binding)
    }
}
