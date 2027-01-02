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
pub use chat_budget::{
    ChatBalance, ChatBudgetBlock, ChatBudgetOwner, ChatBudgetStatus, ChatBudgetView, ChatSpend,
};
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
mod input_history;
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
    ControlDelivery, ControlProgress,
};
pub use actor_control::{
    ActorControlAction, ActorControlAdmission, ActorControlFact, ActorControlState,
};
pub use actor_custody::CustodySweep;
pub use actor_notice::{ActorNoticeFact, ActorNoticeRequest, ActorNoticeState, ActorNoticeView};
pub use actor_peer::{ActorPeerGrant, ActorPeerGrantState, ActorPeerPermission};
pub use actor_queue::inputs;
pub use actor_queue::{
    job_event_queue_id, model_queue_disposition_id, model_queue_request_id,
    queued_input_request_id, ActorQueueFact, ActorQueueRequest, ActorQueueView, AgentSendAdmission,
    ClaimedQueueInput, InputActivity, InputDelivery, InputExecution, QueueAdmission, QueueClaim,
    QueueDriverInput, QueueState, QueueTarget, WebDelivery, WebFollowup,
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
    CommitEvent, CommitEventPage, DurableOperation, PendingRetry, RecoveryHint, RetryCeilings,
    RetryClaim, RetryMode, RetryPolicy, SemanticMaterializationPolicy,
    SemanticMaterializationPolicyResult, SemanticMaterializeResult, SemanticMaterializedFact,
    SemanticSyncApply, SemanticSyncBatch,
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
    ChildDelivery, EventWake, EventWakeSelection, FiniteAckClaim, FiniteCancelClaim,
    FiniteControlAuthority, FiniteSendAuthority, FiniteSendClaim, FiniteSendEnqueue,
    HostControlStart, HostOperationReceipt, PairedMember, PendingChildSend, PendingFiniteSend,
    PreparedAgentCancel, PreparedAgentSend, PreparedEventPublication, PreparedFiniteAck,
    PreparedFiniteCancel, PreparedFiniteSend, PublishedFollowup, SendReceiptMetadata,
    SettledTrialFacts,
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
    approvals, PolicyAdmissionFact, PolicyAdmissionRequest, PolicyAdmissionState,
    PolicyAdmissionSubject,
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
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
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

pub mod embedded;
mod transaction;
pub use embedded::EmbeddedSqlite;

pub const SCHEMA: &str = include_str!("../schema.sql");
pub const MAX_EXPORT_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_SESSION_NODES: usize = 10_000;
const APPLICATION_ID: i64 = 0x41575333;
const LATEST_SCHEMA_VERSION: i64 = 81;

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
    chat_budgets: std::sync::OnceLock<chat_budget::ChatBudgetPolicy>,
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
        rusqlite::Error::Utf8Error(..) =>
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
// Lexical scope only: preserve the original binding and never consult the
// filesystem while accounting. Resolving `..` could cross a symbolic link.
fn project_key(binding: &SessionBinding) -> Result<String> {
    let cwd = &binding.working_directory;
    if !cwd.is_absolute()
        || cwd
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return Err(Error::Config(
            "expected absolute project path without '..'".into(),
        ));
    }
    cwd.components()
        .collect::<PathBuf>()
        .into_os_string()
        .into_string()
        .map_err(|_| Error::Config("project path must be UTF-8".into()))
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
            |r| r.get(0),
        )
        .optional())?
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
    let owner_user_id = session_owner_user(conn, session)?;
    let actor_user = user_for_principal(conn, actor)?;
    history_owner::source::require_session_principal(
        conn,
        session,
        "user",
        actor_user.as_deref().unwrap_or(""),
    )?;
    if actor_user.as_ref() == Some(&owner_user_id) {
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

// Reject incompatible or quarantined State before even creating owner.lock.
// Recheck identity and quarantine on the actual connection under the lock.
fn preflight_state(directory: &Path) -> Result<()> {
    reject_cold_directory(directory)?;
    let database = directory.join("sessions.sqlite3");
    let sidecars = private_sqlite_sidecars(&database)?;
    match fs::symlink_metadata(&database) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return if sidecars != Sidecars::Absent {
                Err(Error::Denied(
                    "SQLite sidecars without an initialized database",
                ))
            } else if !cfg!(any(target_os = "linux", target_os = "macos")) {
                Err(Error::Denied("private Store publication unavailable"))
            } else {
                Ok(())
            };
        }
        Err(error) => return Err(Error::Io(error)),
        Ok(metadata) if !metadata.is_file() => return Err(Error::Denied("unsafe SQLite database")),
        Ok(_) => drop(aw_platform::open_private_existing(&database, false)?),
    }
    // Bootstrap publishes a complete standalone database. Reject even an
    // existing empty file, and check its header before SQLite can create a
    // missing WAL index. Only the WAL-aware view can authorize live access.
    let image = immutable_image(&database)?;
    let connection = if sidecars == Sidecars::Journal {
        require_current_header(&image)?;
        drop(image);
        db(Connection::open_with_flags(
            &database,
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        ))?
    } else {
        image
    };
    validate_live_image(&connection).map(drop)
}

fn immutable_image(path: &Path) -> Result<Connection> {
    let mut uri = url::Url::from_file_path(std::path::absolute(path)?)
        .map_err(|_| Error::Storage("invalid SQLite file path"))?;
    uri.set_query(Some("immutable=1"));
    db(Connection::open_with_flags(
        uri.as_str(),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    ))
}

fn validate_live_image(c: &Connection) -> Result<store_scope::StoreScope> {
    let scope = validate_current_schema(c)?;
    if db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM store_meta WHERE key='cold_restore_quarantine')",
        [],
        |row| row.get::<_, bool>(0),
    ))? {
        return Err(Error::Denied(QUARANTINED));
    }
    Ok(scope)
}

fn open_existing_private_state_file(directory: &Path, name: &str) -> Result<File> {
    aw_platform::open_private_existing(&directory.join(name), true).map_err(|_| {
        Error::Denied("state file requires platform-verified owner-only private custody")
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sidecars {
    Absent,
    Incidental,
    Journal,
}

fn private_sqlite_sidecars(database: &Path) -> Result<Sidecars> {
    let mut state = Sidecars::Absent;
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut path = database.as_os_str().to_owned();
        path.push(suffix);
        let path = Path::new(&path);
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_file() => {
                let file = aw_platform::open_private_existing(path, false)?;
                let len = file.metadata()?.len();
                // SHM or a WAL header alone carries no database pages. Avoid
                // creating a WAL index when rejecting an inconsistent image.
                if (suffix == "-wal" && len > 32) || (suffix == "-journal" && len > 0) {
                    state = Sidecars::Journal;
                } else if state == Sidecars::Absent {
                    state = Sidecars::Incidental;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(Error::Denied("unsafe SQLite sidecar")),
        }
    }
    Ok(state)
}

fn require_standalone_snapshot(path: &Path) -> Result<()> {
    if private_sqlite_sidecars(path)? != Sidecars::Absent {
        return Err(Error::Denied("SQLite backup must not have sidecars"));
    }
    Ok(())
}

fn open_private_snapshot(path: &Path) -> Result<Connection> {
    require_standalone_snapshot(path)?;
    aw_platform::open_private_existing(path, false)?;
    let image = immutable_image(path)?;
    db(image.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;"))?;
    Ok(image)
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

fn require_current_header(c: &Connection) -> Result<()> {
    db(c.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;"))?;
    let version: i64 = db(c.pragma_query_value(None, "user_version", |r| r.get(0)))?;
    let app: i64 = db(c.pragma_query_value(None, "application_id", |r| r.get(0)))?;
    if version != LATEST_SCHEMA_VERSION || app != APPLICATION_ID {
        return Err(Error::Storage(
            "this database does not have the current aw schema; use a fresh state directory",
        ));
    }
    Ok(())
}

// Compare SQLite's own catalog representation, not a second hand-maintained
// list of required tables, constraints, indexes and immutability triggers.
fn validate_schema_objects(c: &Connection) -> Result<()> {
    const CATALOG: &str = "SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL
        AND name NOT GLOB 'sqlite_*' ORDER BY type,name";
    static EXPECTED: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    if EXPECTED.get().is_none() {
        let reference = db(Connection::open_in_memory())?;
        db(reference.execute_batch(SCHEMA))?;
        let mut query = db(reference.prepare(CATALOG))?;
        let definitions = db(query.query_map([], |r| r.get(0)))?;
        let _ = EXPECTED.set(db(definitions.collect())?);
    }
    let mut query = db(c.prepare(CATALOG))?;
    let mut rows = db(query.query([]))?;
    let mismatch = || Error::Storage("database schema objects differ from the current aw schema");
    for expected in EXPECTED.get().expect("initialized above") {
        let row = db(rows.next())?.ok_or_else(mismatch)?;
        if db(row.get_ref(0))? != rusqlite::types::ValueRef::Text(expected.as_bytes()) {
            return Err(mismatch());
        }
    }
    if db(rows.next())?.is_some() {
        return Err(mismatch());
    }
    Ok(())
}

fn validate_current_schema(c: &Connection) -> Result<store_scope::StoreScope> {
    require_current_header(c)?;
    validate_schema_objects(c)?;
    // Require the original singletons. A dirty projection may be rebuilt by
    // the owner, but opening an existing Store must never mint missing roots.
    let scope = event_projection::snapshot(c)?.scope;
    let consistent: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM store_meta WHERE key='schema_epoch' AND value=?1)
            AND EXISTS(SELECT 1 FROM store_meta WHERE key='coordination_schema' AND value='2')
            AND EXISTS(SELECT 1 FROM store_meta WHERE key='restore_generation' AND value=CAST(?2 AS TEXT))
            AND EXISTS(SELECT 1 FROM machines WHERE kind='local' AND authority_store_id=?3
                AND machine_id=(SELECT value FROM store_meta WHERE key='local_machine_id')
                AND node_id=(SELECT value FROM store_meta WHERE key='local_node_id'))
            AND EXISTS(SELECT 1 FROM context_meta WHERE key='authority' AND length(value)>0)
            AND EXISTS(SELECT 1 FROM local_maintenance_lease WHERE singleton=1)
            AND EXISTS(SELECT 1 FROM event_read_checkpoint_key WHERE singleton=1
                AND typeof(secret)='blob' AND length(secret)=32)",
        params![
            LATEST_SCHEMA_VERSION.to_string(),
            scope.restore_generation(),
            scope.id().as_str()
        ],
        |row| row.get(0),
    ))?;
    if !consistent {
        return Err(Error::Storage("inconsistent aw schema or Store metadata"));
    }
    Ok(scope)
}

fn validate_sqlite_integrity(c: &Connection) -> Result<()> {
    let check: String = db(c.query_row("PRAGMA quick_check(1)", [], |row| row.get(0)))?;
    let mut foreign_keys = db(c.prepare("PRAGMA foreign_key_check"))?;
    if check != "ok" || db(foreign_keys.exists([]))? {
        return Err(Error::Storage("SQLite integrity check failed"));
    }
    Ok(())
}

fn open_current_database(path: &Path) -> Result<Connection> {
    let conn = db(Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE,
    ))?;
    validate_live_image(&conn)?;
    configure_connection(&conn)?;
    Ok(conn)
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
            let Ok(conn) = open_current_database(&database) else {
                return;
            };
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
        preflight_state(&directory)?;
        let lock = aw_platform::open_private_rw_create(&directory.join("owner.lock"))
            .map_err(|_| Error::Denied("unsafe owner.lock custody"))?;
        FileExt::try_lock_exclusive(&lock).map_err(|_| {
            Error::Conflict(
                "another aw owner holds this store; use it or a separate state directory",
            )
        })?;
        let path = directory.join("sessions.sqlite3");
        let sidecars = private_sqlite_sidecars(&path)?;
        if !path.try_exists()? && sidecars == Sidecars::Absent {
            create_database(&path)?;
        }
        drop(open_existing_private_state_file(
            &directory,
            "sessions.sqlite3",
        )?);
        let mut conn = open_current_database(&path)?;
        job_exposure::normalize_agent_exposures(&mut conn)?;
        event_projection::normalize(&mut conn)?;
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
        ensure_supported_local_filesystem(&directory)?;
        preflight_state(&directory)?;
        let lock = open_existing_private_state_file(&directory, "owner.lock")?;
        FileExt::try_lock_shared(&lock).map_err(|_| {
            Error::Conflict(
                "an aw owner/service process holds this store; trusted-local direct mode is a separate ownership mode",
            )
        })?;
        let database_file = open_existing_private_state_file(&directory, "sessions.sqlite3")?;
        drop(database_file);
        let database_path = directory.join("sessions.sqlite3");
        private_sqlite_sidecars(&database_path)?;
        let mut conn = open_current_database(&database_path)?;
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
        configure_connection(&c)?;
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
        let mut c = open_current_database(&directory.join("sessions.sqlite3"))?;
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
    /// viewer. All authorization and state reads happen before any new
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
            let current = session_archived_in(&tx, session, &viewer)?;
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
        self.visible_sessions(actor, archived, None, None)
    }

    fn visible_sessions(
        &self,
        actor: &PrincipalId,
        archived: bool,
        after: Option<&aw_store_api::SessionPosition>,
        page: Option<aw_store_api::PageSize>,
    ) -> Result<Vec<SessionInfo>> {
        let c = self.connection()?;
        let actor_user = user_for_principal(&c, actor)?;
        let viewer = actor_user
            .clone()
            .unwrap_or_else(|| format!("principal:{}", actor.as_str()));
        const SELECT:&str="SELECT DISTINCT s.id FROM sessions s LEFT JOIN members m ON m.session_id=s.id WHERE ((m.principal_user_id IS NULL AND m.principal=?1) OR (?2 IS NOT NULL AND (s.owner_user_id=?2 OR m.principal_user_id=?2 OR EXISTS(SELECT 1 FROM session_participation_grants p WHERE p.session_id=s.id AND p.user_id=?2 AND p.status='active' AND p.can_view=1)))) AND COALESCE((SELECT CAST(json_extract(c.payload_json,'$.archived') AS INTEGER) FROM commit_log c WHERE c.kind='session.view.changed' AND c.entity_type='session' AND c.entity_id=s.id AND json_extract(c.payload_json,'$.viewer')=?3 ORDER BY c.seq DESC LIMIT 1),0)=?4";
        let (order, cap) = match page {
            Some(n) => (
                " AND (?5 IS NULL OR (s.created_at,s.id)>(?5,?6)) ORDER BY s.created_at,s.id",
                n.get() + 1,
            ),
            None => (" ORDER BY s.updated_at DESC,s.id LIMIT 200", 200),
        };
        let mut q = db(c.prepare(&format!("{SELECT}{order}")))?;
        let mut rows = if page.is_some() {
            db(q.query(params![
                actor.as_str(),
                actor_user,
                viewer,
                i64::from(archived),
                after.map(|p| p.created_at),
                after.map(|p| p.id.as_str())
            ]))?
        } else {
            db(q.query(params![
                actor.as_str(),
                actor_user,
                viewer,
                i64::from(archived)
            ]))?
        };
        let mut visible = Vec::new();
        while let Some(row) = db(rows.next())? {
            let id: String = db(row.get(0))?;
            match context::authorized_session_record(&c, &id, actor) {
                Ok(record) => visible.push(record.into_info(&c, &id)?),
                Err(Error::Denied(_)) => {}
                Err(error) => return Err(error),
            }
            if visible.len() == cap {
                break;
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

    // Maintenance preflight must not acquire a write lease just to read identity.
    fn validated_store_scope(&self) -> Result<store_scope::StoreScope> {
        let connection = self.coordination_connection()?;
        coordination::validate_ordinary_access(&connection)?;
        validate_live_image(&connection)
    }

    pub fn backup(&self, destination: &Path) -> Result<()> {
        require_standalone_snapshot(destination)?;
        let live = self.validated_store_scope()?;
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
            let image = open_private_snapshot(destination)?;
            if validate_live_image(&image)? != live {
                return Err(Error::Storage("backup Store identity changed"));
            }
            validate_sqlite_integrity(&image)?;
            drop(image);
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

    /// Restore a current SQLite snapshot of this same store. owner.lock remains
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
        let mut source_conn = open_private_snapshot(&source)?;
        // Pin the checked snapshot through the copy. Reject foreign or malformed
        // images before any ordinary-access, maintenance or vault lease writes.
        let source_tx = db(source_conn.transaction())?;
        let source_scope = validate_live_image(&source_tx)?;
        validate_sqlite_integrity(&source_tx)?;
        let live_scope = self.validated_store_scope()?;
        if source_scope.id() != live_scope.id() {
            return Err(Error::Conflict(
                "restore source belongs to another store; semantic import is required instead",
            ));
        }

        let lease =
            self.acquire_local_maintenance_lease("restore", Duration::from_secs(30 * 60))?;
        let staged = (|| -> Result<(Connection, coordination::ProcessIdentity)> {
            if lease.holder_process_id != process.process_id
                || lease.store_generation != process.store_generation
            {
                return Err(Error::Conflict(
                    "Store owner changed during restore preflight",
                ));
            }
            let mut staged = db(Connection::open_in_memory())?;
            copy_sqlite_backup(&source_tx, &mut staged, "restore staging")?;
            if validate_live_image(&staged)? != source_scope {
                return Err(Error::Conflict("restore staging Store identity changed"));
            }
            let next = coordination::prepare_restore_snapshot(
                &mut staged,
                &process,
                lease.store_generation,
                source_scope.restore_generation(),
            )?;
            // Rebind the derived Event index before publishing the new StoreScope.
            event_projection::normalize(&mut staged)?;
            source_compatibility::revalidate(&mut staged, &self.inner.source_drivers, false)?;
            validate_sqlite_integrity(&staged)?;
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
            if let Some(policy) = self.inner.chat_budgets.get() {
                policy.freeze();
            }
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

// A crash during bootstrap must not leave an empty or partial live Store.
// The exclusive owner publishes a closed, standalone image without overwrite.
#[cfg(unix)]
fn create_database(path: &Path) -> Result<()> {
    let staged = path.with_file_name(id(".aw-init")?);
    let file = private_new(&staged)?;
    let result: Result<()> = (|| {
        let mut c = db(Connection::open_with_flags(
            &staged,
            OpenFlags::SQLITE_OPEN_READ_WRITE,
        ))?;
        initialize(&mut c)?;
        db(c.close().map_err(|(_, e)| e))?;
        require_standalone_snapshot(&staged)?;
        file.sync_all()?;
        aw_platform::publish_private_new(&staged, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    result?;
    aw_platform::sync_parent(path)?;
    Ok(())
}

#[cfg(not(unix))]
fn create_database(_: &Path) -> Result<()> {
    Err(Error::Denied("private Store publication unavailable"))
}

fn initialize(c: &mut Connection) -> Result<()> {
    let pages: i64 = db(c.pragma_query_value(None, "page_count", |row| row.get(0)))?;
    if pages != 0 {
        return Err(Error::Storage("expected a fresh SQLite database"));
    }
    db(c.execute_batch(
        "PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;",
    ))?;
    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
    db(tx.execute_batch(SCHEMA))?;
    db(tx.pragma_update(None, "application_id", APPLICATION_ID))?;
    db(tx.pragma_update(None, "user_version", LATEST_SCHEMA_VERSION))?;
    db(tx.execute(
        "INSERT INTO store_meta(key,value) VALUES('schema_epoch',?1)",
        [LATEST_SCHEMA_VERSION.to_string()],
    ))?;
    event_projection::seed(&tx)?;
    event_read::initialize_key(&tx)?;
    validate_live_image(&tx)?;
    validate_sqlite_integrity(&tx)?;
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
fn session_archived_in(connection: &Connection, session: &str, viewer: &str) -> Result<bool> {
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
    Ok(current.unwrap_or_default() != 0)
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

/// Derive the initial namespace at branch creation. Subsequent reads use
/// the frozen `agent_state_current` binding.
pub(crate) fn initial_agent_binding_in(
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
    fn fresh_schema_refuses_other_databases_without_modifying_them() {
        for (version, app) in [
            (80, APPLICATION_ID),
            (LATEST_SCHEMA_VERSION + 1, APPLICATION_ID),
            (LATEST_SCHEMA_VERSION, 0),
            (0, APPLICATION_ID),
            (0, 0),
        ] {
            let mut c = Connection::open_in_memory().unwrap();
            c.execute_batch(
                "CREATE TABLE retained(text TEXT); INSERT INTO retained VALUES ('keep');",
            )
            .unwrap();
            c.pragma_update(None, "user_version", version).unwrap();
            c.pragma_update(None, "application_id", app).unwrap();
            assert!(matches!(initialize(&mut c), Err(Error::Storage(_))));
            assert_eq!(
                c.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                    .unwrap(),
                version
            );
            assert_eq!(
                c.query_row("SELECT text FROM retained", [], |row| row
                    .get::<_, String>(0))
                    .unwrap(),
                "keep"
            );
            assert_eq!(
                c.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row
                    .get::<_, u32>(0))
                    .unwrap(),
                1
            );
        }
        let mut c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE removed(t); DROP TABLE removed;")
            .unwrap();
        assert!(initialize(&mut c).is_err());
    }

    #[test]
    fn incomplete_schema_cannot_receive_new_writes() {
        let store = SessionStore::in_memory().unwrap();
        let c = store.connection().unwrap();
        c.execute_batch("DROP INDEX one_active_run_per_root")
            .unwrap();
        assert!(validate_live_image(&c).is_err());
    }

    #[test]
    fn missing_checkpoint_key_is_not_reseeded_or_normalized_away() {
        let store = SessionStore::in_memory().unwrap();
        let c = store.connection().unwrap();
        c.execute_batch(
            "DELETE FROM event_read_checkpoint_key; UPDATE event_projection_state SET dirty=1;",
        )
        .unwrap();
        let before = c.total_changes();
        assert!(validate_live_image(&c).is_err());
        assert_eq!(c.total_changes(), before);
    }

    #[test]
    fn prompt_projection_preserves_membership_and_exact_order() {
        let full = |artifact_ids| context::PromptContextProjection {
            artifact_ids,
            prefix_bytes: None,
        };
        let (store, actor, session, branch) = read_fixture();
        let c = store.connection().unwrap();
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
        let owner_user = session_owner_user(&c, &session.id).unwrap();
        for artifact in ["ca_projection_a", "ca_projection_b"] {
            c.execute(
                "INSERT INTO context_artifacts(id,owner,plan_id,operation_id,body,created_at,owner_user_id)
                 VALUES(?1,?2,NULL,NULL,'{}',1,?3)",
                params![artifact, actor.as_str(), owner_user],
            )
            .unwrap();
            c.execute(
                "INSERT INTO context_prompt_attachments(prompt_node,artifact_id) VALUES('n_projection',?1)",
                [artifact],
            ).unwrap();
        }
        let before = node_in(&c, &session.id, "n_projection").unwrap();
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
        validate_live_image(&c).unwrap();
        assert_eq!(
            node_in(&c, &session.id, "n_projection").unwrap().payload,
            before.payload
        );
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
    fn auxiliary_quiescence_uses_owner_indexes() {
        let (store, actor, session, branch) = read_fixture();
        let c = store.connection().unwrap();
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
        validate_live_image(&c).unwrap();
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
        validate_live_image(&c).unwrap();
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
    fn context_quiescence_uses_target_indexes() {
        let (store, actor, session, branch) = read_fixture();
        let c = store.connection().unwrap();
        let body = json(&serde_json::json!({
            "target": {
                "session_id": session.id,
                "branch_id": branch.id,
                "head": branch.head,
                "revision": branch.revision,
            }
        }))
        .unwrap();
        let actor_user = session_owner_user(&c, &session.id).unwrap();
        c.execute(
            "INSERT INTO context_plans(id,actor,target_session,body,digest,created_at,actor_user_id)
             VALUES('cp_upgrade',?1,?2,?3,?4,1,?5)",
            params![actor.as_str(), session.id, body, "a".repeat(64), actor_user],
        )
        .unwrap();
        c.execute(
            "INSERT INTO context_operations(id,actor,request_id,plan_id,fingerprint,turn_id,state,created_at,actor_user_id)
             VALUES('cs_upgrade',?1,'upgrade','cp_upgrade','original',1,'started',1,?2)",
            params![actor.as_str(), actor_user],
        )
        .unwrap();
        validate_live_image(&c).unwrap();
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
            "unbound intent has no native pin"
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
        validate_live_image(&c).unwrap();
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
            let turn = aw_agent_core::TurnRecord {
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

impl aw_store_api::SessionListing for SessionStore {
    fn page(
        &self,
        actor: &PrincipalId,
        after: Option<&aw_store_api::SessionPosition>,
        size: aw_store_api::PageSize,
    ) -> Result<aw_store_api::SessionPage> {
        aw_store_api::SessionPage::from_ordered(
            self.visible_sessions(actor, false, after, Some(size))?,
            size,
        )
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
