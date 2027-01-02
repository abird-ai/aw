//! Backend-neutral persistence contract.
//!
//! This crate deliberately contains no SQLite, filesystem, PostgreSQL, LevelDB,
//! network or platform-specific code. Backends declare capabilities explicitly;
//! callers must not infer authority/durability from a backend name.

pub mod admission;
pub mod transition;
pub mod workflow;

#[cfg(feature = "erasure")]
pub mod erasure;

use aw_agent_core::{
    AgentExecutionBinding, CompactionPlan, HistoryState, PrincipalId, Result, SummaryJournal,
    TurnJournal,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, future::Future, path::PathBuf, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreCapability {
    Sessions,
    Branches,
    Forks,
    Journal,
    ArchiveImport,
    ArchiveExport,
    Checkpoints,
    ContextFlow,
    EffectRecovery,
    Coordination,
    MultiProcess,
    MultiUser,
    SharedProviderAccounts,
    Identity,
    DistributedResources,
    SemanticSync,
    BackupRestore,
    Migrations,
    /// Backend can safely hold authority-bearing private state/credentials,
    /// not merely user-owned conversation transcripts.
    PrivateStateAuthority,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StoreCapabilities(BTreeSet<StoreCapability>);

impl StoreCapabilities {
    pub fn new(values: impl IntoIterator<Item = StoreCapability>) -> Self {
        Self(values.into_iter().collect())
    }
    pub fn contains(&self, capability: StoreCapability) -> bool {
        self.0.contains(&capability)
    }
    pub fn require(&self, capability: StoreCapability) -> Result<()> {
        if self.contains(capability) {
            Ok(())
        } else {
            Err(aw_agent_core::Error::Denied(
                "selected store backend does not provide this capability",
            ))
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = StoreCapability> + '_ {
        self.0.iter().copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreKind {
    Memory,
    Jsonl,
    Sqlite,
    Postgres,
    LevelDb,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreDescriptor {
    pub kind: StoreKind,
    pub name: String,
    pub durable: bool,
    pub capabilities: StoreCapabilities,
}

/// Keyset in immutable creation order, not a snapshot or an access token.
/// Reauthorize on every page. A concurrent addition can appear on a later page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionPosition {
    pub created_at: i64,
    pub id: String,
}

impl SessionPosition {
    pub fn of(session: &SessionInfo) -> Self {
        Self {
            created_at: session.created_at,
            id: session.id.clone(),
        }
    }
    pub fn precedes(&self, session: &SessionInfo) -> bool {
        (self.created_at, &self.id) < (session.created_at, &session.id)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PageSize(usize);
impl PageSize {
    pub fn new(n: usize) -> Result<Self> {
        if !(1..=128).contains(&n) {
            return Err(aw_agent_core::Error::Limit(
                "Session page size must be 1..128",
            ));
        }
        Ok(Self(n))
    }
    pub fn get(self) -> usize {
        self.0
    }
}

pub struct SessionPage {
    pub items: Vec<SessionInfo>,
    pub next: Option<SessionPosition>,
}
impl SessionPage {
    /// Supply one lookahead row under the same authorized read.
    pub fn from_ordered(mut items: Vec<SessionInfo>, size: PageSize) -> Result<Self> {
        if items.len() > size.get() + 1
            || items
                .windows(2)
                .any(|w| (w[0].created_at, &w[0].id) >= (w[1].created_at, &w[1].id))
        {
            return Err(aw_agent_core::Error::Storage("invalid Session page"));
        }
        let next = (items.len() > size.get()).then(|| SessionPosition::of(&items[size.get() - 1]));
        items.truncate(size.get());
        Ok(Self { items, next })
    }
}

pub trait SessionListing: StoreBackend {
    fn page(
        &self,
        actor: &PrincipalId,
        after: Option<&SessionPosition>,
        size: PageSize,
    ) -> Result<SessionPage>;
}

pub trait StoreBackend: Send + Sync {
    fn descriptor(&self) -> StoreDescriptor;
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SessionBinding {
    pub working_directory: PathBuf,
    pub tool_root: PathBuf,
    pub system_prompt: String,
    pub profile_hint: String,
    pub model_hint: String,
    /// Digest of endpoint/auth-reference configuration, never a secret.
    pub destination_fingerprint: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionInfo {
    pub id: String,
    pub owner: PrincipalId,
    pub title: String,
    #[serde(default)]
    pub imported: bool,
    #[serde(default)]
    pub workspace_id: String,
    pub binding: SessionBinding,
    pub root_node: String,
    pub next_turn: u64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BranchInfo {
    pub id: String,
    pub session_id: String,
    pub name: String,
    pub head: String,
    pub revision: u64,
    pub active_run: Option<String>,
}

/// Backend-authenticated immutable Agent identity derived from one executable
/// Session/branch. These are canonical handle components only; this value is
/// evidence, never an execution grant or another Agent mapping database.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AgentBindingInfo {
    pub session_id: String,
    pub branch_id: String,
    pub domain_handle: String,
    pub identity_handle: String,
    pub project_handle: String,
    pub agent_handle: String,
    pub session_created_at: i64,
    pub branch_created_at: i64,
}

impl AgentBindingInfo {
    pub fn canonical_ref(&self) -> String {
        format!(
            "/d:{}/i:{}/p:{}/a:{}",
            self.domain_handle, self.identity_handle, self.project_handle, self.agent_handle
        )
    }

    /// For an authenticated backend result only. Checks transport shape,
    /// not the caller's authority to execute.
    pub fn into_execution_binding(self) -> Result<AgentExecutionBinding> {
        AgentExecutionBinding::from_trusted_host(
            self.canonical_ref(),
            self.session_id,
            self.branch_id,
        )
    }

    pub fn is_root_agent(&self) -> bool {
        self.agent_handle == "0"
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionView {
    pub session: SessionInfo,
    pub branch: BranchInfo,
    pub history: HistoryState,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortableSession {
    pub version: u32,
    pub title: String,
    /// Informational source working directory. Import chooses a fresh trusted
    /// execution binding; this path is never authority by itself.
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    pub source: PortableSessionSource,
    pub history: HistoryState,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortableSessionSource {
    pub backend: StoreKind,
    pub session_id: String,
    pub branch_id: String,
    #[serde(default)]
    pub parent_session: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContextInfo {
    pub active_turns: usize,
    pub completed_turns: usize,
    pub context_bytes: usize,
    pub history_bytes: usize,
    pub checkpoint: bool,
    pub budget_bytes: usize,
}

/// Backend-selected active branch. The journal is the durability boundary used
/// by the agent; implementations may be transactional or append-only.
pub trait SessionCursor: Send + Sync {
    fn session_id(&self) -> &str;
    fn branch(&self) -> Result<BranchInfo>;
    fn view(&self) -> Result<SessionView>;
    fn journal(&self) -> Arc<dyn TurnJournal>;
    /// Optional backend-owned CAS and paid summary journal for bounded active
    /// projection advances. The default fails closed; full SQLite continues to
    /// use its existing authorized ContextFlow service instead of duplicating it.
    fn compaction_journal(&self, _plan: CompactionPlan) -> Result<Arc<dyn SummaryJournal>> {
        Err(aw_agent_core::Error::Denied(
            "backend does not expose compacted-tail journaling",
        ))
    }
    /// Apply ONLY an already settled successful summary, never regenerate it.
    /// Returns the new active tail; immutable raw history stays in the backend.
    fn apply_compaction(&self, _request_id: &str) -> Result<HistoryState> {
        Err(aw_agent_core::Error::Denied(
            "backend does not expose compacted-tail CAS",
        ))
    }
    /// Inspect a settled-but-unapplied successful summary after process crash
    /// WITHOUT making a new provider request. None means no ready CAS.
    fn compaction_ready(&self) -> Result<Option<String>> {
        Ok(None)
    }
}

/// One authorized snapshot and the original writer for exactly that branch.
/// Not serializable; the journal must still fence each admission.
pub struct OpenedBranch {
    view: SessionView,
    owner: Arc<dyn TurnJournal>,
}

impl OpenedBranch {
    pub fn new(view: SessionView, owner: Arc<dyn TurnJournal>) -> Result<Self> {
        let scope = owner
            .invocation_scope()?
            .ok_or(aw_agent_core::Error::Denied("missing branch journal scope"))?;
        if view.session.id != view.branch.session_id
            || scope.session_id != view.session.id
            || scope.branch_id != view.branch.id
            || scope.session_id.is_empty()
            || scope.branch_id.is_empty()
        {
            return Err(aw_agent_core::Error::Conflict(
                "journal differs from authorized branch",
            ));
        }
        Ok(Self { view, owner })
    }

    pub fn view(&self) -> &SessionView {
        &self.view
    }

    /// Transfer history and its owner together. Never enroll request disclosure.
    pub fn journal(self) -> aw_agent_core::SessionJournal {
        aw_agent_core::SessionJournal::Recorded(self.view.history, self.owner)
    }
}

/// Static, bounded Session support. The host supplies already scoped access;
/// implementations recheck the current owner at each I/O boundary.
pub trait SessionAccess: Sync {
    fn create(
        &self,
        title: &str,
        binding: SessionBinding,
    ) -> impl Future<Output = Result<OpenedBranch>> + Send;
    fn open(
        &self,
        session: &str,
        branch: &str,
    ) -> impl Future<Output = Result<OpenedBranch>> + Send;
    fn list(
        &self,
        after: Option<&SessionPosition>,
        limit: usize,
    ) -> impl Future<Output = Result<SessionPage>> + Send;
    fn fork(&self, request: &workflow::Fork) -> impl Future<Output = Result<OpenedBranch>> + Send;
}

/// Blocking owners must reauthorize and compare the exact source inside the write.
pub trait SessionFork: StoreBackend {
    fn fork_at(&self, actor: &PrincipalId, request: &workflow::Fork) -> Result<OpenedBranch>;
}

/// Common single-user session operations. Richer backends expose extra service
/// APIs separately, guarded by StoreCapabilities.
pub trait SessionBackend: StoreBackend {
    fn create(
        &self,
        owner: &PrincipalId,
        title: &str,
        binding: SessionBinding,
    ) -> Result<(SessionInfo, BranchInfo, Arc<dyn SessionCursor>)>;

    fn open(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<Arc<dyn SessionCursor>>;

    fn list(&self, owner: &PrincipalId) -> Result<Vec<SessionInfo>>;
    fn set_title(&self, owner: &PrincipalId, session: &str, title: &str) -> Result<SessionInfo>;
    fn branches(&self, owner: &PrincipalId, session: &str) -> Result<Vec<BranchInfo>>;

    /// Resolve one already-existing executable Session/branch into its stable
    /// Agent namespace identity. Parsing defaults must never create a binding.
    fn agent_binding(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<AgentBindingInfo>;

    /// Discover existing Agent roots in immutable creation order. This must not
    /// create Sessions, branches, principals or projects.
    fn agent_bindings(&self, owner: &PrincipalId) -> Result<Vec<AgentBindingInfo>>;

    fn fork(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
        name: &str,
    ) -> Result<Arc<dyn SessionCursor>>;

    fn export_document(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<PortableSession>;

    fn import_document(
        &self,
        owner: &PrincipalId,
        document: PortableSession,
        binding: SessionBinding,
    ) -> Result<(SessionInfo, BranchInfo, Arc<dyn SessionCursor>)>;
}

/// Submit a bounded local I/O operation. Cancellation detaches the waiter;
/// already entered writes still require inspection at the original owner.
#[cfg(feature = "blocking")]
pub async fn blocking<T: Send + 'static>(
    op: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    // Bound submitted jobs, including abandoned waiters. Only the worker releases its slot.
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(32);
    let slot = SLOTS
        .acquire()
        .await
        .map_err(|_| aw_agent_core::Error::Unavailable("local storage closing"))?;
    tokio::runtime::Handle::try_current()
        .map_err(|_| aw_agent_core::Error::Unavailable("local storage requires a Tokio runtime"))?
        .spawn_blocking(move || {
            let _slot = slot;
            op()
        })
        .await
        .map_err(|_| {
            aw_agent_core::Error::Storage("storage task lost; inspect original operation")
        })?
}
