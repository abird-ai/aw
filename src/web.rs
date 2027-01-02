//! Local and paired browser owners with optional durable session/branch state.
//! Authorized opaque account/model IDs may be selected. Tools require host grants.
//! The original private Actor accepts bounded media. Reconnecting reads its receipt.
use aw_agent_core::{
    AccountDescriptor, Agent, AgentEvent, CancellationToken, Error, InvocationIdentity,
    PrincipalId, ProviderAccounts, Result, ToolRecord, TurnRecord as Turn,
};
use aw_store::SessionStore;
use axum::{
    extract::{ConnectInfo, DefaultBodyLimit, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::sse::Event,
    response::{Html, IntoResponse, Response, Sse},
    routing::{get, post},
    Extension, Json, Router,
};
use futures_util::{stream, FutureExt};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    convert::Infallible,
    future::Future,
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use subtle::ConstantTimeEq;
use tokio::{
    net::TcpListener,
    sync::{broadcast, OwnedSemaphorePermit, Semaphore},
    time::Instant,
};

use crate::{
    config,
    context::ExecutionContext,
    sessions::{self, PersistentSession},
    LocalToolOptions,
};
mod agent_view;
#[cfg(target_os = "linux")]
pub mod service;
mod trusted;
use trusted::devices;
pub use trusted::TrustedWeb;
mod origin;
pub use origin::validate_launch_origins;
use origin::{announce_web, resolve_browser_origin, BrowserOrigin, BrowserOrigins, WebDestination};
#[cfg(target_os = "linux")]
mod approval;
#[cfg(target_os = "linux")]
mod composer_input;
#[cfg(any(feature = "surfaces", all(feature = "team", target_os = "linux")))]
mod confirmation;
mod context_flow;
mod delegation;
#[cfg(feature = "surfaces")]
mod dock;
#[cfg(target_os = "linux")]
mod followup_queue;
#[cfg(target_os = "linux")]
mod foreground;
#[cfg(target_os = "linux")]
mod native;
#[cfg(feature = "prompt-media")]
mod prompt_attachments;
mod prompt_history;
mod prompt_input;
#[cfg(target_os = "linux")]
mod side;
#[cfg(feature = "surfaces")]
mod surface_read;
#[cfg(all(feature = "team", target_os = "linux"))]
pub mod team;
#[cfg(feature = "surfaces")]
mod workspace;
#[cfg(feature = "surfaces")]
pub use aw_surfaces::Options as WorkspaceOptions;
#[cfg(not(feature = "surfaces"))]
#[derive(Clone, Debug, Default)]
pub struct WorkspaceOptions;

#[cfg(not(feature = "surfaces"))]
mod workspace {
    use super::*;

    pub(super) async fn capabilities() -> ApiResult<Json<serde_json::Value>> {
        Ok(Json(serde_json::json!({
            "enabled": false,
            "hint": "this build omits human workspace surfaces"
        })))
    }

    pub(super) async fn action(
        Extension(app): Extension<AppState>,
        _payload: std::result::Result<
            Json<serde_json::Value>,
            axum::extract::rejection::JsonRejection,
        >,
    ) -> ApiResult<Json<serde_json::Value>> {
        if app.0.owned_sessions_only {
            return Err(ApiError(
                StatusCode::FORBIDDEN,
                "workspace services are not granted to shared participants",
            ));
        }
        Err(ApiError(
            StatusCode::NOT_IMPLEMENTED,
            "this build omits human workspace surfaces",
        ))
    }

    pub(super) async fn remote_capabilities(
        Extension(app): Extension<AppState>,
        _payload: std::result::Result<
            Json<serde_json::Value>,
            axum::extract::rejection::JsonRejection,
        >,
    ) -> ApiResult<Json<serde_json::Value>> {
        action(Extension(app), _payload).await
    }

    pub(super) async fn remote_action(
        Extension(app): Extension<AppState>,
        _payload: std::result::Result<
            Json<serde_json::Value>,
            axum::extract::rejection::JsonRejection,
        >,
    ) -> ApiResult<Json<serde_json::Value>> {
        action(Extension(app), _payload).await
    }

    pub(super) async fn script() -> impl IntoResponse {
        (
            [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
            include_str!("../web/workspace.js"),
        )
    }

    pub(super) async fn model() -> impl IntoResponse {
        (
            [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
            include_str!("../web/workspace-model.js"),
        )
    }

    pub(super) async fn styles() -> impl IntoResponse {
        (
            [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
            include_str!("../web/workspace.css"),
        )
    }
}

const PAIR_TTL: Duration = Duration::from_secs(300);
const SESSION_TTL: Duration = Duration::from_secs(8 * 60 * 60);
/// One human-owner authority with up to four independent browser cookie jars.
/// Sibling cookies are *not* separate accounts; logout revokes all of them.
const MAX_OWNER_BROWSER_SESSIONS: usize = 4;
const MAX_BROWSER_INVITES_PER_MINUTE: usize = 4;
const MAX_RECEIPTS: usize = 256;
const WORKER_LOST: &str = "Session worker lost; execution unavailable. \
    Inspect the original Turn and any effects. Do not replay.";
const MAX_EVENT_CLIENTS: usize = 8;
const API_BODY_LIMIT: usize = aw_agent_core::limits::MAX_PROMPT_BYTES + 4096;
const CSP:&str="default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";
const STYLE_NONCE_PLACEHOLDER: &str = "__AW_STYLE_NONCE__";

#[derive(Clone)]
struct HtmlStyleNonce(String);

#[derive(Clone)]
struct AppState(Arc<AppInner>, Authority);
#[derive(Clone, Copy)]
enum Authority {
    Browser,
    Trusted(u64),
    Local(u32),
    LocalWeb,
}
#[cfg(target_os = "linux")]
type LocalControl = Arc<aw_host::Control<crate::agent_jobs::Router>>;

struct AppInner {
    local_owner_uid: Option<u32>,
    #[cfg(target_os = "linux")]
    local_control: Arc<tokio::sync::RwLock<Option<LocalControl>>>,
    /// The sole exported binding is retired permanently on an execution view replacement.
    #[cfg(target_os = "linux")]
    local_control_retired: CancellationToken,
    owned_sessions_only: bool,
    browser: BrowserOrigins,
    auth: Mutex<Auth>,
    trust: Option<trusted::Trust>,
    session: Arc<Session>,
    shutdown: CancellationToken,
    event_slots: Arc<Semaphore>,
    branch_read_slots: Arc<Semaphore>,
    #[cfg(feature = "surfaces")]
    surfaces: Option<Arc<aw_surfaces::SurfaceHost>>,
    #[cfg(feature = "surfaces")]
    surface_slots: Arc<Semaphore>,
    #[cfg(feature = "surfaces")]
    remote_workspace_router: Option<Arc<dyn RemoteWorkspaceTargetRouter>>,
    csp: String,
    context_job: Mutex<Option<context_flow::Job>>,
    context_recipients: Mutex<BTreeMap<String, String>>,
    local_settings: Option<Mutex<LocalSettingsState>>,
    retry_config: Option<Arc<config::FileConfig>>,
    chatgpt_setup: Mutex<Option<ChatGptSetupState>>,
    delegation: Mutex<delegation::Registry>,
    #[cfg(feature = "surfaces")]
    dock: Mutex<dock::Registry>,
}
#[cfg(feature = "surfaces")]
pub use aw_surfaces::{
    RemoteWorkspaceTargetDescriptor, RemoteWorkspaceTargetError, RemoteWorkspaceTargetErrorCode,
    RemoteWorkspaceTargetRouter,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ResourceSummary {
    #[serde(default)]
    pub context: Vec<String>,
    #[serde(default)]
    pub skills: Vec<String>,
}

#[derive(Clone)]
pub struct LocalWebOptions {
    pub config_path: Option<PathBuf>,
    pub file_config: config::FileConfig,
    pub profiles: BTreeMap<String, config::Profile>,
    pub settings: config::Settings,
    pub context: ExecutionContext,
    pub tools: LocalToolOptions,
    pub state_dir: Option<PathBuf>,
    /// Existing owner Store shared with provider custody and later Session creation.
    pub store: Option<aw_store::SessionStore>,
    pub title: Option<String>,
    pub domain_selector: Option<String>,
    pub workspace_selector: Option<String>,
    pub resources: ResourceSummary,
    #[cfg(feature = "surfaces")]
    pub remote_workspace_router: Option<Arc<dyn RemoteWorkspaceTargetRouter>>,
}

#[derive(Clone, Debug, Serialize)]
struct ChatGptSetupModel {
    slug: String,
    display_name: String,
}

#[derive(Clone, Debug, Serialize)]
struct ChatGptSetupState {
    operation_id: String,
    profile_name: String,
    host_id: String,
    connector_id: String,
    status: String,
    authorization_url: Option<String>,
    models: Vec<ChatGptSetupModel>,
    error: Option<String>,
    #[serde(skip)]
    cancel: CancellationToken,
}

struct LocalSettingsState {
    config_path: Option<PathBuf>,
    file_config: config::FileConfig,
    profiles: BTreeMap<String, config::Profile>,
    settings: config::Settings,
    context: ExecutionContext,
    tools: LocalToolOptions,
    state_dir: Option<PathBuf>,
    title: Option<String>,
    domain_selector: Option<String>,
    workspace_selector: Option<String>,
}
impl From<LocalWebOptions> for LocalSettingsState {
    fn from(value: LocalWebOptions) -> Self {
        Self {
            config_path: value.config_path,
            file_config: value.file_config,
            profiles: value.profiles,
            settings: value.settings,
            context: value.context,
            tools: value.tools,
            state_dir: value.state_dir,
            title: value.title,
            domain_selector: value.domain_selector,
            workspace_selector: value.workspace_selector,
        }
    }
}

struct PendingInvite {
    hash: [u8; 32],
    expires: Instant,
    issuer: Authority,
    id: u64,
}

struct Auth {
    pairing_hash: [u8; 32],
    pairing_expires: Instant,
    used: bool,
    cookie_hash: Option<[u8; 32]>,
    /// Secondary distinct HttpOnly cookies share this owner's expiry and
    /// revocation. They do not add an Actor, provider or grant.
    sibling_cookie_hashes: Vec<[u8; 32]>,
    invite: Option<PendingInvite>,
    invite_issuances: Vec<Instant>,
    session_expires: Option<Instant>,
    failures: Vec<Instant>,
    devices: Vec<devices::Device>,
}
struct Session {
    agent: Arc<tokio::sync::Mutex<Agent>>,
    // Never substitute mutable view labels for the original local registration.
    #[cfg(target_os = "linux")]
    opening_account: Option<aw_agent_core::ProviderSelection>,
    persistence: Mutex<Option<PersistentSession>>,
    web_actor: Mutex<Option<crate::actor_owner::Service>>,
    #[cfg(target_os = "linux")]
    side_slot: Arc<Semaphore>,
    store: Option<aw_store::SessionStore>,
    admission: tokio::sync::Mutex<()>,
    accounts: ProviderAccounts,
    actor: PrincipalId,
    state: Mutex<SessionState>,
    events: broadcast::Sender<WireEvent>,
}
#[derive(Clone)]
enum ForegroundRun {
    Web {
        receipt: u64,
        owner: Option<Arc<crate::actor_owner::Service>>,
        #[cfg(target_os = "linux")]
        followups: Vec<foreground::SubmittedFollowup>,
        #[cfg(target_os = "linux")]
        question: Option<Arc<composer_input::question::Waiting>>,
        #[cfg(target_os = "linux")]
        approval: Option<Arc<approval::Waiting>>,
        #[cfg(target_os = "linux")]
        side: Option<Arc<side::Live>>,
        cancel: CancellationToken,
    },
    #[cfg(target_os = "linux")]
    Input {
        owner: Arc<crate::actor_owner::Service>,
        cancel: CancellationToken,
    },
}

impl ForegroundRun {
    fn web_receipt(&self) -> Option<u64> {
        match self {
            Self::Web { receipt, .. } => Some(*receipt),
            #[cfg(target_os = "linux")]
            Self::Input { .. } => None,
        }
    }

    fn cancel(&self) {
        match self {
            Self::Web { cancel, .. } => cancel.cancel(),
            #[cfg(target_os = "linux")]
            Self::Input { cancel, .. } => cancel.cancel(),
        }
    }
}

struct SessionState {
    #[cfg(all(feature = "surfaces", target_os = "linux"))]
    files: workspace::files::Activity,
    snapshot: Snapshot,
    next_run: u64,
    worker_lost: bool,
    // A shared draft has its own journal, never the participant's private worker.
    draft_agent: Option<Arc<tokio::sync::Mutex<Agent>>>,
    running: Option<ForegroundRun>,
    receipts: BTreeMap<String, ([u8; 32], Receipt)>,
    completions: BTreeMap<u64, serde_json::Value>,
}
impl SessionState {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            busy: self.running.is_some(),
            ..self.snapshot.clone()
        }
    }
}

#[derive(Clone, Debug, Serialize)]
struct SettingsProfileView {
    name: String,
    dialect: config::Dialect,
    local: Option<config::ModelContract>,
    profile: config::Profile,
    stored_key: bool,
    credential_available: bool,
    builtin: bool,
    is_default: bool,
}
#[derive(Clone, Debug, Serialize)]
struct SettingsView {
    dialects: Vec<(config::ProviderKind, &'static [config::Dialect])>,
    profiles: Vec<SettingsProfileView>,
    default_profile: Option<String>,
    config_path: Option<String>,
    ui: config::UiConfig,
    local_single_user: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    notice: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ConnectionAuth {
    Keep,
    Key,
    Environment,
    None,
}

impl<'de> Deserialize<'de> for crate::connection_keys::ApiKey {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        Self::new(zeroize::Zeroizing::new(String::deserialize(deserializer)?))
            .map_err(|_| serde::de::Error::custom("invalid API key"))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsProfileCommand {
    name: String,
    #[serde(default)]
    create_only: bool,
    kind: config::ProviderKind,
    dialect: Option<config::Dialect>,
    base_url: String,
    default_model: Option<String>,
    #[serde(default)]
    models: Vec<String>,
    auth: Option<ConnectionAuth>,
    api_key: Option<crate::connection_keys::ApiKey>,
    api_key_env: Option<String>,
    #[serde(default)]
    allow_insecure_http: bool,
    #[serde(default)]
    make_default: bool,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsNameCommand {
    name: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChatGptSetupCommand {
    operation_id: String,
    #[serde(default)]
    model: Option<String>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsUiCommand {
    #[serde(default)]
    status_lines: Option<Vec<config::StatusLineConfig>>,
    #[serde(default)]
    status_line: Option<Vec<config::StatusItem>>,
    tui_mode: config::TuiMode,
    theme: config::ThemeMode,
    editor_padding_x: u8,
    output_padding: u8,
    #[serde(default)]
    workspace_editor_padding_x: Option<u8>,
    #[serde(default)]
    workspace_output_padding: Option<u8>,
    autocomplete_max_visible: u8,
    show_performance: bool,
    show_ttft: bool,
    show_waterfall: bool,
    show_thinking: bool,
    show_tool_calls: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountChoice {
    pub id: String,
    pub allowed_models: Vec<String>,
    pub account_kind: String,
    pub payer: aw_agent_core::BillingOwner,
    pub credential_custody: aw_agent_core::CredentialCustody,
    pub inference_executor: String,
}
impl From<AccountDescriptor> for AccountChoice {
    fn from(a: AccountDescriptor) -> Self {
        Self {
            id: a.id,
            allowed_models: a.allowed_models.into_iter().collect(),
            account_kind: match a.owner {
                aw_agent_core::AccountOwner::User(_) => "personal",
                aw_agent_core::AccountOwner::Server(_) => "shared-server",
            }
            .into(),
            payer: a.payer,
            credential_custody: a.credential_custody,
            inference_executor: a.inference_executor,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub instance: String,
    pub sequence: u64,
    pub revision: u64,
    pub model: String,
    pub profile: String,
    pub turns: Vec<Turn>,
    pub pending: Option<Pending>,
    /// The foreground Agent is occupied, including an Input submitted outside the web UI.
    #[serde(default)]
    pub busy: bool,
    /// The current owner can admit media on its original durable Actor.
    #[serde(default)]
    pub prompt_attachments: bool,
    #[serde(default)]
    pub structured_answers: bool,
    #[serde(default)]
    pub followup_queue: bool,
    pub last_error: Option<String>,
    #[serde(default)]
    pub identity: Option<InvocationIdentity>,
    #[serde(default)]
    pub accounts: Vec<AccountChoice>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub tool_host: String,
    #[serde(default)]
    pub needs_reconciliation: bool,
    #[serde(default)]
    pub saved: Option<SavedSelection>,
    #[serde(default)]
    pub context_checkpoint: bool,
    #[serde(default)]
    pub context_blocks: Vec<aw_agent_core::ContextBlock>,
    #[serde(default)]
    pub resources: ResourceSummary,
    #[serde(default)]
    pub recovery_hints: Vec<aw_store::RecoveryHint>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedSelection {
    pub session_id: String,
    pub branch_id: String,
    pub branch_name: String,
    pub head: String,
    pub branch_revision: u64,
    pub title: String,
    pub imported: bool,
}
fn saved_selection(p: &PersistentSession) -> Result<SavedSelection> {
    let b = p.handle.branch()?;
    let s = p.store.session(&p.actor, p.handle.session_id())?;
    Ok(SavedSelection {
        session_id: s.id,
        branch_id: b.id,
        branch_name: b.name,
        head: b.head,
        branch_revision: b.revision,
        title: s.title,
        imported: s.imported,
    })
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pending {
    pub run_id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steer: Option<SteerTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<ApprovalRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side_generation: Option<u64>,
    pub prompt: String,
    pub answer: String,
    #[serde(default)]
    pub tool_records: Vec<ToolRecord>,
    #[serde(default)]
    pub identity: Option<InvocationIdentity>,
}
pub use aw_client::protocol::{ApprovalRef, SteerTarget};
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Receipt {
    run_id: u64,
    revision: u64,
    #[serde(default)]
    state: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    parts: Vec<aw_store::WebPartDescriptor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    output_schema_sha256: Option<String>,
}
impl From<aw_store::WebReceipt> for Receipt {
    fn from(r: aw_store::WebReceipt) -> Self {
        Self {
            run_id: r.run_id,
            revision: r.revision,
            state: r.state,
            parts: r.parts,
            output_schema_sha256: r.output_schema_sha256,
        }
    }
}
#[derive(Clone)]
struct WireEvent {
    sequence: u64,
    kind: &'static str,
    data: serde_json::Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairCommand {
    code: String,
    #[serde(default)]
    trust: bool,
    name: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PromptCommand {
    /// Internal explicit recovery selection; never part of the Input fingerprint.
    #[serde(skip)]
    resume_revision: Option<u64>,
    /// Canonical native submission must use the original durable Actor.
    #[serde(skip)]
    canonical_agent: Option<aw_control::AgentRef>,
    /// Admission precondition only; never a target selector or part of the Input.
    #[cfg(feature = "surfaces")]
    expected_draft_scope: Option<String>,
    #[cfg(feature = "surfaces")]
    reviewed_file: Option<workspace::ReviewedFile>,
    #[cfg(feature = "structured-output")]
    #[serde(default, deserialize_with = "prompt_input::present_schema")]
    output_schema: Option<Box<serde_json::value::RawValue>>,
    #[cfg(feature = "prompt-media")]
    #[serde(default, deserialize_with = "prompt_attachments::bounded")]
    attachments: Vec<String>,
    request_id: String,
    expected_revision: u64,
    prompt: String,
    #[serde(default)]
    account_id: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    branch_id: Option<String>,
    #[serde(default)]
    retry_operation_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AcknowledgeCommand {
    expected_revision: u64,
    confirmed_inspected: bool,
    expected_instance: Option<String>,
    session_id: Option<String>,
    branch_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CancelCommand {
    run_id: u64,
    expected_instance: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResetCommand {
    expected_revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenCommand {
    expected_revision: u64,
    session_id: String,
    branch: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ForkCommand {
    expected_revision: u64,
    name: String,
    #[serde(default)]
    at_node: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckpointCommand {
    expected_revision: u64,
    summary: String,
}

#[derive(Debug)]
struct ApiError(StatusCode, &'static str);
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({"error":self.1}))).into_response()
    }
}
type ApiResult<T> = std::result::Result<T, ApiError>;
fn api_error(error: Error) -> ApiError {
    match error {
        Error::Unavailable(WORKER_LOST) => ApiError(StatusCode::SERVICE_UNAVAILABLE, WORKER_LOST),
        Error::Denied(_) => ApiError(
            StatusCode::FORBIDDEN,
            "session/action not permitted by current context",
        ),
        Error::Conflict(_) => ApiError(
            StatusCode::CONFLICT,
            "session, target or receipt changed; inspect and refresh",
        ),
        Error::Limit(_) => ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "bounded store/view limit reached; use CLI checkpoint/export",
        ),
        Error::Config(_) | Error::Protocol(_) => {
            ApiError(StatusCode::BAD_REQUEST, "invalid session operation")
        }
        _ => ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "durable state unavailable; do not replay; inspect/restart owner",
        ),
    }
}
async fn store_work<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "store worker failed"))?
        .map_err(api_error)
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn revoke_delegations(app: &AppState) {
    lock(&app.0.delegation).revoke_all();
}

async fn shutdown_browser_resources(app: &AppState) {
    revoke_delegations(app);
    #[cfg(target_os = "linux")]
    approval::close_browser_wait(&app.0.session);
    #[cfg(target_os = "linux")]
    side::drain(&app.0.session).await;
    #[cfg(feature = "surfaces")]
    if let Some(host) = app.0.surfaces.clone() {
        let _ = tokio::task::spawn_blocking(move || host.shutdown()).await;
    }
}

fn hash(value: &[u8]) -> [u8; 32] {
    Sha256::digest(value).into()
}
fn random_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| Error::Config("OS randomness unavailable".into()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn valid_token(token: &str) -> bool {
    token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit())
}
fn safe_json(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(';').next().unwrap_or("").trim() == "application/json")
}

async fn bind_web(listen: SocketAddr) -> Result<TcpListener> {
    TcpListener::bind(listen).await.map_err(|error| {
        Error::Io(std::io::Error::new(
            error.kind(),
            format!("cannot listen on {listen}: {error}"),
        ))
    })
}

/// Explicit ephemeral owner for SDK tests/consumers. The normal CLI uses
/// serve_with_state unless --no-state was explicitly selected.
pub async fn serve<C>(agent: Agent, listen: SocketAddr, shutdown: C) -> Result<()>
where
    C: Future<Output = ()> + Send + 'static,
{
    serve_with_state(agent, None, listen, shutdown).await
}
pub async fn serve_with_state<C>(
    agent: Agent,
    persistence: Option<PersistentSession>,
    listen: SocketAddr,
    shutdown: C,
) -> Result<()>
where
    C: Future<Output = ()> + Send + 'static,
{
    serve_with_workspace(agent, persistence, None, listen, shutdown).await
}
/// Same runtime with optional human workspace grants. No service is enabled by opening a tab alone.
pub async fn serve_with_workspace<C>(
    agent: Agent,
    persistence: Option<PersistentSession>,
    options: Option<WorkspaceOptions>,
    listen: SocketAddr,
    shutdown: C,
) -> Result<()>
where
    C: Future<Output = ()> + Send + 'static,
{
    serve_with_workspace_origin(agent, persistence, options, listen, None, shutdown).await
}

pub async fn serve_with_workspace_origin<C>(
    agent: Agent,
    persistence: Option<PersistentSession>,
    options: Option<WorkspaceOptions>,
    listen: SocketAddr,
    configured_browser_origin: impl IntoIterator<Item = String>,
    shutdown: C,
) -> Result<()>
where
    C: Future<Output = ()> + Send + 'static,
{
    WebLaunch::default()
        .serve_paired(
            agent,
            persistence,
            options,
            listen,
            configured_browser_origin,
            shutdown,
        )
        .await
}

/// Execution policy for an existing owner, independent of browser Settings access.
pub struct WebSession {
    persistence: Option<PersistentSession>,
    config: Option<Arc<config::FileConfig>>,
}

impl From<Option<PersistentSession>> for WebSession {
    fn from(persistence: Option<PersistentSession>) -> Self {
        Self {
            persistence,
            config: None,
        }
    }
}

impl WebSession {
    pub fn configured(
        persistence: Option<PersistentSession>,
        config: &config::FileConfig,
    ) -> Result<Self> {
        // Paired browsers cannot lazily bind State, even with a shared account.
        if persistence.is_none() && !config.chat_budget.is_empty() {
            return Err(Error::Denied(
                "chat budgets require the SQLite Session owner",
            ));
        }
        Ok(Self {
            persistence,
            config: Some(Self::policy(config)),
        })
    }

    fn policy(config: &config::FileConfig) -> Arc<config::FileConfig> {
        Arc::new(config::FileConfig {
            model_policy: config.model_policy.clone(),
            model_scope: config.model_scope.clone(),
            chat_budget: config.chat_budget.clone(),
            ..Default::default()
        })
    }
}

/// Foreground by default, even when a parent process is itself supervised.
#[derive(Debug, Default)]
pub struct WebLaunch {
    #[cfg(target_os = "linux")]
    notify: Option<std::os::unix::net::UnixDatagram>,
}

impl WebLaunch {
    fn ready(self, _app: &AppState, code: Option<&str>) -> Result<()> {
        #[cfg(target_os = "linux")]
        if let Some(notify) = self.notify {
            return service::ready(notify, _app, code.is_some());
        }
        if let Some(code) = code {
            eprintln!("Pairing code (one use, expires in 5 minutes): {code}");
        }
        Ok(())
    }

    pub async fn serve_paired<C>(
        self,
        agent: Agent,
        persistence: impl Into<WebSession>,
        options: Option<WorkspaceOptions>,
        listen: SocketAddr,
        configured_browser_origin: impl IntoIterator<Item = String>,
        shutdown: C,
    ) -> Result<()>
    where
        C: Future<Output = ()> + Send + 'static,
    {
        let listener = bind_web(listen).await?;
        let address = listener.local_addr()?;
        let browser = resolve_browser_origin(address, configured_browser_origin)?;
        let pairing_code = random_token()?;
        let session = persistence.into();
        let durable = session.persistence.is_some();
        let (router, app) = application_with_workspace_origin(
            agent,
            session,
            options,
            address,
            &pairing_code,
            Some(browser),
        )?;
        announce_web(address, &app.0.browser);
        self.ready(&app, Some(&pairing_code))?;
        if lock(&app.0.session.state).snapshot.accounts.is_empty() {
            eprintln!("No model configured. Set up a default in local aw /connections or pass --model-id and restart.");
        } else {
            let mode = if durable {
                "durable history"
            } else {
                "memory only"
            };
            eprintln!(
                "Paired browser · {mode}. Only explicitly granted accounts and tools are available."
            );
        }
        serve_browser(listener, router, app, shutdown).await
    }
}

async fn serve_browser<L, C>(listener: L, router: Router, app: AppState, shutdown: C) -> Result<()>
where
    L: axum::serve::Listener,
    L::Addr: std::fmt::Debug,
    WebDestination:
        for<'a> axum::extract::connect_info::Connected<axum::serve::IncomingStream<'a, L>>,
    C: Future<Output = ()> + Send + 'static,
{
    // Expired browser authority cannot leave a shell control surface live.
    let expiry_app = app.clone();
    let watchdog = tokio::spawn(async move {
        if matches!(expiry_app.1, Authority::LocalWeb) {
            return; // No pairing or browser credentials to expire.
        }
        loop {
            tokio::select! { _=expiry_app.0.shutdown.cancelled()=>break, _=tokio::time::sleep(Duration::from_secs(5))=>{} }
            let expired = {
                let auth = lock(&expiry_app.0.auth);
                auth.used && !auth_alive_at(&auth)
            };
            if expired {
                if expiry_app.0.trust.is_some() {
                    if let Some(token) = &lock(&expiry_app.0.session.state).running {
                        token.cancel();
                    }
                }
                shutdown_browser_resources(&expiry_app).await;
                break;
            }
        }
    });
    let stop = app.clone();
    let served = axum::serve(
        listener,
        router.into_make_service_with_connect_info::<WebDestination>(),
    )
    .with_graceful_shutdown(async move {
        shutdown.await;
        stop.0.shutdown.cancel();
        if let Some(token) = &lock(&stop.0.session.state).running {
            token.cancel();
        }
    })
    .await;
    app.0.shutdown.cancel();
    watchdog.abort();
    shutdown_browser_resources(&app).await;
    let retired = retire_session(&app).await;
    served?;
    retired
}

// Wait for journal settlement before closing a quiescent lease, including
// a shared read-only draft. Never turn a timeout into apparent clean shutdown.
async fn retire_session(app: &AppState) -> Result<()> {
    tokio::time::timeout(Duration::from_secs(5), async {
        let session = &app.0.session;
        while lock(&session.state).running.is_some() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let draft = lock(&session.state).draft_agent.clone();
        let retired = session.agent.lock().await.retire_session_worker().await;
        if let Some(draft) = draft {
            draft.lock().await.retire_session_worker().await?;
        }
        retired
    })
    .await
    .map_err(|_| Error::Timeout)?
}

/// Single-user owner UI without pairing. Every client that can reach the
/// listener has owner access, including over a network or wildcard bind.
/// Host and Origin checks protect browser requests, not client identity.
pub async fn serve_single_user<C>(
    agent: Agent,
    persistence: Option<PersistentSession>,
    options: Option<WorkspaceOptions>,
    local: LocalWebOptions,
    listen: SocketAddr,
    shutdown: C,
) -> Result<()>
where
    C: Future<Output = ()> + Send + 'static,
{
    serve_single_user_origin(agent, persistence, options, local, listen, None, shutdown).await
}

pub async fn serve_single_user_origin<C>(
    agent: Agent,
    persistence: Option<PersistentSession>,
    options: Option<WorkspaceOptions>,
    local: LocalWebOptions,
    listen: SocketAddr,
    configured_browser_origin: impl IntoIterator<Item = String>,
    shutdown: C,
) -> Result<()>
where
    C: Future<Output = ()> + Send + 'static,
{
    WebLaunch::default()
        .serve_local(
            agent,
            persistence,
            options,
            local,
            listen,
            configured_browser_origin,
            shutdown,
        )
        .await
}

impl WebLaunch {
    /// Serve unpaired owner access on the requested address. See [`serve_single_user`].
    #[allow(clippy::too_many_arguments)]
    pub async fn serve_local<C>(
        self,
        agent: Agent,
        persistence: Option<PersistentSession>,
        options: Option<WorkspaceOptions>,
        local: LocalWebOptions,
        listen: SocketAddr,
        configured_browser_origin: impl IntoIterator<Item = String>,
        shutdown: C,
    ) -> Result<()>
    where
        C: Future<Output = ()> + Send + 'static,
    {
        let listener = bind_web(listen).await?;
        let address = listener.local_addr()?;
        let browser = resolve_browser_origin(address, configured_browser_origin)?;
        let code = random_token()?; // retained only for shared router construction; never shown/used.
        let uid = local.context.effective_uid;
        let (router, app) = application_scoped(
            agent,
            persistence,
            ApplicationScope {
                workspace_options: options,
                browser,
                pairing_code: code,
                local_owner_uid: uid,
                owned_sessions_only: false,
                authority: Authority::LocalWeb,
                local_settings: Some(local),
            },
        )?;
        announce_web(address, &app.0.browser);
        if !address.ip().is_loopback() {
            eprintln!(
                "Warning: --web-mode local gives anyone who can reach {address} owner access \
                 without pairing, including Settings and enabled tools."
            );
        } else {
            eprintln!(
                "Local single-user mode · no pairing · configure providers/models in Settings."
            );
        }
        self.ready(&app, None)?;
        serve_browser(listener, router, app, shutdown).await
    }
}

/// One Unix-principal owner for native clients and an explicitly enabled paired
/// browser. `aw web` retains its separate browser principal and old defaults.
/// This is local Linux IPC, not remote hosting, OIDC or a personal-key bridge.
#[cfg(target_os = "linux")]
pub async fn serve_local_owner<C>(
    agent: Agent,
    persistence: Option<PersistentSession>,
    options: Option<WorkspaceOptions>,
    socket: &std::path::Path,
    http: Option<SocketAddr>,
    shutdown: C,
) -> Result<()>
where
    C: Future<Output = ()> + Send + 'static,
{
    serve_local_owner_origin(agent, persistence, options, socket, http, None, shutdown).await
}

#[cfg(target_os = "linux")]
pub async fn serve_local_owner_origin<C>(
    agent: Agent,
    persistence: Option<PersistentSession>,
    options: Option<WorkspaceOptions>,
    socket: &std::path::Path,
    http: Option<SocketAddr>,
    configured_browser_origin: impl IntoIterator<Item = String>,
    shutdown: C,
) -> Result<()>
where
    C: Future<Output = ()> + Send + 'static,
{
    serve_local_owner_with_options(
        agent,
        persistence,
        LocalOwnerOptions {
            workspace: options,
            socket,
            http,
            browser_origin: configured_browser_origin,
            control: None,
        },
        shutdown,
    )
    .await
}

/// Listener configuration for the existing same-user owner.
#[cfg(target_os = "linux")]
pub struct LocalOwnerOptions<'a, Origins = Option<String>> {
    pub workspace: Option<WorkspaceOptions>,
    pub socket: &'a std::path::Path,
    pub http: Option<SocketAddr>,
    pub browser_origin: Origins,
    /// Original Store, Unix principal and Agent used for the selected Control methods.
    pub control: Option<Arc<aw_host::Control<crate::agent_jobs::Router>>>,
}

/// Methods exported on the existing Unix owner socket. Each call checks its original grants.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug)]
pub struct LocalControlSelection {
    pub writes: aw_client::local::JobWrites,
    /// Observe standing directory watches and replay their changes under the bound owner's read grant.
    pub watch_events: bool,
}

#[cfg(target_os = "linux")]
impl Default for LocalControlSelection {
    fn default() -> Self {
        Self {
            writes: aw_client::local::JobWrites::OUTPUT_ACK,
            watch_events: false,
        }
    }
}

/// Explicit Control socket options. Domain owners authorize every selected operation.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, Default)]
pub struct LocalControlOptions {
    methods: LocalControlSelection,
    agent_create: bool,
    harness_prepare: bool,
    harness_activate: bool,
    harness_list: bool,
    harness_reads: bool,
    create_task: bool,
    create_harness: bool,
    child_turns: bool,
    child_agents: bool,
    child_history: bool,
    child_send: bool,
    child_cancel: bool,
    agent_send: bool,
    register_watch: bool,
    subscribe_watch: bool,
    register_alarm: bool,
    observe_alarms: bool,
    observe_turns: bool,
    observe_agent: bool,
    turn_history: bool,
}

#[cfg(target_os = "linux")]
impl LocalControlSelection {
    /// Select keyed registration of directory change streams on this socket.
    pub fn with_watch_registration(self, enabled: bool) -> LocalControlOptions {
        LocalControlOptions {
            methods: self,
            register_watch: enabled,
            ..Default::default()
        }
    }
}

#[cfg(target_os = "linux")]
impl LocalControlOptions {
    /// Allow private creation under the bound Agent. Initial tasks need a separate opt-in.
    pub fn with_agent_create(mut self, enabled: bool) -> Self {
        self.agent_create = enabled;
        self
    }

    /// Allow keyed preparation of immutable harness candidates under this origin.
    pub fn with_harness_prepare(mut self, enabled: bool) -> Self {
        self.harness_prepare = enabled;
        self
    }

    /// Allow harness activation on the private child selected by its creation key.
    pub fn with_harness_activate(mut self, enabled: bool) -> Self {
        self.harness_activate = enabled;
        self
    }

    /// List private candidates prepared under the socket's bound Agent.
    pub fn with_harness_list(mut self, enabled: bool) -> Self {
        self.harness_list = enabled;
        self
    }

    /// Export exact candidate reads and diffs under the original Store's visibility checks.
    pub fn with_harness_reads(mut self, enabled: bool) -> Self {
        self.harness_reads = enabled;
        self
    }

    /// Allow an initial user task on an explicitly selected private creation.
    pub fn with_create_task(mut self, enabled: bool) -> Self {
        self.create_task = enabled;
        self
    }

    /// Allow an exact prepared revision on an explicitly selected private creation.
    pub fn with_create_harness(mut self, enabled: bool) -> Self {
        self.create_harness = enabled;
        self
    }

    /// Allow agents.send to target a child selected by its original creation key.
    pub fn with_child_send(mut self, enabled: bool) -> Self {
        self.child_send = enabled;
        self
    }

    /// Allow jobs.cancel on one admitted private child Turn selected by its original Input.
    pub fn with_child_cancel(mut self, enabled: bool) -> Self {
        self.child_cancel = enabled;
        self
    }

    /// Allow jobs.get on the private child Agent selected by its parent's creation key.
    pub fn with_child_agents(mut self, enabled: bool) -> Self {
        self.child_agents = enabled;
        self
    }

    /// Allow jobs.list to page one private child's Turn history by its parent's creation key.
    pub fn with_child_history(mut self, enabled: bool) -> Self {
        self.child_history = enabled;
        self
    }

    /// Allow a child's admitted initial or follow-up Turn to be selected by its original keys.
    pub fn with_child_turns(mut self, enabled: bool) -> Self {
        self.child_turns = enabled;
        self
    }

    /// Allow direct text submission to the socket's own foreground Agent.
    pub fn with_agent_send(mut self, enabled: bool) -> Self {
        self.agent_send = enabled;
        self
    }

    /// Allow keyed, non-waking alarm registration on an existing Turn of the attached Agent.
    pub fn with_alarm_registration(mut self, enabled: bool) -> Self {
        self.register_alarm = enabled;
        self
    }

    /// Allow status for the issuing Agent's alarms. Selecting the cancel write also permits retirement.
    pub fn with_alarm_observation(mut self, enabled: bool) -> Self {
        self.observe_alarms = enabled;
        self
    }

    /// Allow jobs.get on the socket's bound Agent, including its visible active Turn.
    pub fn with_agent_observation(mut self, enabled: bool) -> Self {
        self.observe_agent = enabled;
        self
    }

    /// Allow fixed-cut Turn history pages for this socket's bound Agent.
    pub fn with_turn_history(mut self, enabled: bool) -> Self {
        self.turn_history = enabled;
        self
    }

    /// Allow exact Turn observations and, with the cancel write, cancellation of a foreground Turn.
    pub fn with_turn_observation(mut self, enabled: bool) -> Self {
        self.observe_turns = enabled;
        self
    }

    /// Allow the bound Agent to receive durable Event inputs from its own directory watches.
    /// The socket must also export directory watch observation.
    pub fn with_watch_subscription(mut self, enabled: bool) -> Self {
        self.subscribe_watch = enabled;
        self
    }
}

#[cfg(target_os = "linux")]
impl From<LocalControlSelection> for LocalControlOptions {
    fn from(methods: LocalControlSelection) -> Self {
        methods.with_watch_registration(false)
    }
}

/// Serve with finite observations and output acknowledgement on an enabled Control socket.
/// Select other finite writes with [`serve_local_owner_with_writes`].
#[cfg(target_os = "linux")]
pub async fn serve_local_owner_with_options<C>(
    agent: Agent,
    persistence: Option<PersistentSession>,
    options: LocalOwnerOptions<'_, impl IntoIterator<Item = String>>,
    shutdown: C,
) -> Result<()>
where
    C: Future<Output = ()> + Send + 'static,
{
    serve_local_owner_with_control(
        agent,
        persistence,
        options,
        LocalControlSelection::default(),
        shutdown,
    )
    .await
}

/// Serve an existing owner with the selected finite writes on its Unix socket.
/// Each selected write still requires the original Agent's current native grants.
#[cfg(target_os = "linux")]
pub async fn serve_local_owner_with_writes<C>(
    agent: Agent,
    persistence: Option<PersistentSession>,
    options: LocalOwnerOptions<'_, impl IntoIterator<Item = String>>,
    writes: aw_client::local::JobWrites,
    shutdown: C,
) -> Result<()>
where
    C: Future<Output = ()> + Send + 'static,
{
    serve_local_owner_with_control(
        agent,
        persistence,
        options,
        LocalControlSelection {
            writes,
            ..Default::default()
        },
        shutdown,
    )
    .await
}

/// Serve the original bound owner with independently selected Job writes and directory watch observation.
#[cfg(target_os = "linux")]
pub async fn serve_local_owner_with_control<C>(
    agent: Agent,
    persistence: Option<PersistentSession>,
    options: LocalOwnerOptions<'_, impl IntoIterator<Item = String>>,
    selection: LocalControlSelection,
    shutdown: C,
) -> Result<()>
where
    C: Future<Output = ()> + Send + 'static,
{
    serve_local_owner_with_selection(agent, persistence, options, selection.into(), shutdown).await
}

/// Serve the original bound owner with its selected Job writes and directory watch operations.
#[cfg(target_os = "linux")]
pub async fn serve_local_owner_with_selection<C>(
    agent: Agent,
    persistence: Option<PersistentSession>,
    options: LocalOwnerOptions<'_, impl IntoIterator<Item = String>>,
    selection: LocalControlOptions,
    shutdown: C,
) -> Result<()>
where
    C: Future<Output = ()> + Send + 'static,
{
    serve_local_owner_with_actor(agent, persistence, options, selection, None, shutdown).await
}

/// Share the already installed Actor controller with the browser on this local owner.
#[cfg(target_os = "linux")]
pub async fn serve_local_owner_with_actor<C>(
    agent: Agent,
    persistence: impl Into<WebSession>,
    options: LocalOwnerOptions<'_, impl IntoIterator<Item = String>>,
    selection: LocalControlOptions,
    actor_owner: Option<crate::actor_owner::Service>,
    shutdown: C,
) -> Result<()>
where
    C: Future<Output = ()> + Send + 'static,
{
    let session = persistence.into();
    if let Some(owner) = &actor_owner {
        let target = session
            .persistence
            .as_ref()
            .ok_or(Error::Denied("web Actor requires a saved Session"))?;
        let (_, session, branch, _, _) = owner.bound_peer_scope();
        if !owner.shares_store(&target.store)
            || session != target.handle.session_id()
            || branch != target.handle.branch()?.id
            || !owner.supports_list_tools(&agent.tool_binding_authority())
        {
            return Err(Error::Denied(
                "web Actor differs from the original foreground Agent",
            ));
        }
        owner.verify_rpc_agent(&agent)?;
    }
    let LocalOwnerOptions {
        workspace: options,
        socket,
        http,
        browser_origin: configured_browser_origin,
        control,
    } = options;
    let uid = aw_client::local::effective_uid().map_err(|e| Error::Config(e.to_string()))?;
    if agent.actor().as_str() != format!("unix:{uid}") {
        return Err(Error::Denied(
            "local server actor does not match effective Unix account",
        ));
    }
    let bound =
        aw_client::local::BoundSocket::bind(socket).map_err(|e| Error::Config(e.to_string()))?;
    let listener = if let Some(address) = http {
        Some(bind_web(address).await?)
    } else {
        None
    };
    let address = match &listener {
        Some(l) => l.local_addr()?,
        None => SocketAddr::from(([127, 0, 0, 1], 0)),
    };
    let mut configured_browser_origin = configured_browser_origin.into_iter().peekable();
    if listener.is_none() && configured_browser_origin.peek().is_some() {
        return Err(Error::Config(
            "browser origin requires an enabled owner HTTP listener".into(),
        ));
    }
    let browser = resolve_browser_origin(address, configured_browser_origin)?;
    let code = random_token()?;
    let (router, app) = application_configured_origin(
        agent,
        session,
        options,
        address,
        &code,
        Some(browser),
        Some(uid),
    )?;
    if actor_owner.is_some() {
        let mut state = lock(&app.0.session.state);
        state.snapshot.prompt_attachments = cfg!(feature = "prompt-media");
        state.snapshot.structured_answers = cfg!(feature = "structured-output");
        state.snapshot.followup_queue = true;
    }
    *lock(&app.0.session.web_actor) = actor_owner;
    if let Some(control) = control {
        let agent = app.0.session.agent.lock().await;
        let (persistent, binding) = lock(&app.0.session.persistence)
            .clone()
            .zip(agent.execution_binding())
            .filter(|(p, origin)| {
                control.is_bound_to(&p.store, agent.actor(), origin.canonical_ref())
            })
            .ok_or(Error::Denied(
                "local Control must belong to this Store, Unix principal and Agent",
            ))?;
        let cancel = selection.methods.writes.cancel;
        let mut control = Arc::unwrap_or_clone(control)
            .with_source_cancellation_limited_to(
                cancel && selection.methods.watch_events,
                cancel && selection.observe_alarms,
            )
            .with_turn_history(selection.turn_history);
        // A supplied creator can own live children even when this socket cannot create.
        if !(selection.agent_create
            || selection.harness_activate
            || selection.child_history
            || (selection.child_cancel && cancel))
            || !control.has_persistent_store()
            || control.child_worker_owner().is_none()
        {
            control = control.without_creator();
        }
        if selection.subscribe_watch {
            control = control.with_directory_watch_subscriptions();
        }
        if selection.agent_send && control.has_persistent_store() {
            let host = Arc::downgrade(&app.0);
            control = control.with_foreground_agent_send(move |request, owner| {
                let host = host
                    .upgrade()
                    .ok_or(Error::Unavailable("local owner stopped"))?;
                foreground::send(&host, request, owner)
            });
        }
        if selection.observe_turns && cancel && control.has_persistent_store() {
            let store = &persistent.store;
            let session = store.session(agent.actor(), binding.session_id())?;
            let epoch = store
                .workspace_writer(agent.actor(), None, &session.workspace_id)?
                .writer_epoch;
            store.actor_input_writer_fence(agent.actor(), binding.session_id(), epoch)?;
            let session = app.0.session.clone();
            let journal = persistent.handle;
            control = control.with_foreground_turn_cancellation(move |request| {
                // Snapshot the original owner; it proves the exact Turn at delivery.
                let running = lock(&session.state).running.clone();
                match running {
                    Some(ForegroundRun::Input { owner, .. }) => owner.host_cancel(request),
                    Some(ForegroundRun::Web {
                        owner: Some(owner), ..
                    }) => owner.host_cancel(request),
                    Some(ForegroundRun::Web {
                        receipt,
                        cancel,
                        owner: None,
                        ..
                    }) => journal.cancel_foreground_turn(request, epoch, Some((receipt, cancel))),
                    None => journal.cancel_foreground_turn(request, epoch, None),
                }
            });
        }
        *app.0.local_control.write().await = Some(Arc::new(control));
    }
    eprintln!("aw owner: {} · unix:{uid}", socket.display());
    eprintln!("Attach uses explicitly configured OWNER accounts/tools; no client credentials are uploaded or inferred.");
    if listener.is_some() {
        announce_web(address, &app.0.browser);
        eprintln!("Pairing code (one use, expires in 5 minutes): {code}");
        eprintln!("EXPLICIT GRANT: pairing this browser uses the same Unix-owner principal, saved-session access and configured account authority.");
    }
    let native_app = app.clone();
    let native = native::serve(native_app, bound, selection);
    let stop = app.0.shutdown.clone();
    let browser = async move {
        if let Some(listener) = listener {
            axum::serve(
                listener,
                router.into_make_service_with_connect_info::<WebDestination>(),
            )
            .with_graceful_shutdown(async move { stop.cancelled().await })
            .await
        } else {
            std::future::pending::<std::io::Result<()>>().await
        }
    };
    tokio::pin!(native);
    tokio::pin!(browser);
    tokio::pin!(shutdown);
    // Browser-only terminal grants still expire independently of Unix attach.
    let expiry_app = app.clone();
    let watchdog = tokio::spawn(async move {
        loop {
            tokio::select! {_ = expiry_app.0.shutdown.cancelled()=>break,_ = tokio::time::sleep(Duration::from_secs(5))=>{}}
            let expired = {
                let auth = lock(&expiry_app.0.auth);
                auth.used && !auth_alive_at(&auth)
            };
            if expired {
                shutdown_browser_resources(&expiry_app).await;
                break;
            }
        }
    });
    let outcome = tokio::select! {
        _ = &mut shutdown=>Ok(()),
        result = &mut native=>result,
        result = &mut browser=>result.map_err(Error::Io),
    };
    app.0.shutdown.cancel();
    watchdog.abort();
    if let Some(token) = &lock(&app.0.session.state).running {
        token.cancel();
    }
    // Joined ownership includes Control work whose client disconnected during dispatch.
    let retired = retire_local_control(app.0.local_control.clone().write_owned().await).await;
    shutdown_browser_resources(&app).await;
    outcome.and(retired).and(retire_session(&app).await)
}

#[cfg(target_os = "linux")]
fn retire_local_control(
    mut binding: tokio::sync::OwnedRwLockWriteGuard<Option<LocalControl>>,
) -> impl Future<Output = Result<()>> {
    // Transfer ownership before the next await. A disconnected view change
    // cannot interrupt retirement or let shutdown pass an unjoined worker.
    let retire = binding.take().map(|control| {
        tokio::task::spawn_blocking(move || {
            let _binding = binding;
            control
                .child_worker_owner()
                .map_or(Ok(()), |workers| workers.retire())
        })
    });
    async move {
        if let Some(retire) = retire {
            retire
                .await
                .map_err(|_| Error::Storage("child worker retirement task panicked"))??;
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "oidc"))]
fn application(
    agent: Agent,
    address: SocketAddr,
    pairing_code: &str,
) -> Result<(Router, AppState)> {
    application_with_state(agent, None, address, pairing_code)
}
#[cfg(test)]
fn application_with_state(
    agent: Agent,
    persistence: Option<PersistentSession>,
    address: SocketAddr,
    pairing_code: &str,
) -> Result<(Router, AppState)> {
    application_with_workspace(agent, persistence, None, address, pairing_code)
}
struct ApplicationScope {
    workspace_options: Option<WorkspaceOptions>,
    browser: BrowserOrigins,
    pairing_code: String,
    local_owner_uid: Option<u32>,
    owned_sessions_only: bool,
    authority: Authority,
    local_settings: Option<LocalWebOptions>,
}

#[cfg(test)]
fn application_with_workspace(
    agent: Agent,
    persistence: Option<PersistentSession>,
    workspace_options: Option<WorkspaceOptions>,
    address: SocketAddr,
    pairing_code: &str,
) -> Result<(Router, AppState)> {
    application_with_workspace_origin(
        agent,
        persistence,
        workspace_options,
        address,
        pairing_code,
        None,
    )
}
fn application_with_workspace_origin(
    agent: Agent,
    persistence: impl Into<WebSession>,
    workspace_options: Option<WorkspaceOptions>,
    address: SocketAddr,
    pairing_code: &str,
    browser: Option<BrowserOrigins>,
) -> Result<(Router, AppState)> {
    application_configured_origin(
        agent,
        persistence,
        workspace_options,
        address,
        pairing_code,
        browser,
        None,
    )
}
#[cfg(test)]
fn application_configured(
    agent: Agent,
    persistence: Option<PersistentSession>,
    workspace_options: Option<WorkspaceOptions>,
    address: SocketAddr,
    pairing_code: &str,
    local_owner_uid: Option<u32>,
) -> Result<(Router, AppState)> {
    application_configured_origin(
        agent,
        persistence,
        workspace_options,
        address,
        pairing_code,
        None,
        local_owner_uid,
    )
}
fn application_configured_origin(
    agent: Agent,
    persistence: impl Into<WebSession>,
    workspace_options: Option<WorkspaceOptions>,
    address: SocketAddr,
    pairing_code: &str,
    browser: Option<BrowserOrigins>,
    local_owner_uid: Option<u32>,
) -> Result<(Router, AppState)> {
    application_scoped(
        agent,
        persistence,
        ApplicationScope {
            workspace_options,
            browser: match browser {
                Some(policy) => policy,
                None => resolve_browser_origin(address, None)?,
            },
            pairing_code: pairing_code.to_owned(),
            local_owner_uid,
            owned_sessions_only: false,
            authority: Authority::Browser,
            local_settings: None,
        },
    )
}
fn application_scoped(
    agent: Agent,
    persistence: impl Into<WebSession>,
    scope: ApplicationScope,
) -> Result<(Router, AppState)> {
    application_with_trust(agent, persistence, scope, None)
}

fn application_with_trust(
    mut agent: Agent,
    persistence: impl Into<WebSession>,
    scope: ApplicationScope,
    trust: Option<(trusted::Trust, bool)>,
) -> Result<(Router, AppState)> {
    let WebSession {
        mut persistence,
        config,
    } = persistence.into();
    // The listener determines browser origins, not which principal serves requests.
    let valid_authority = match scope.authority {
        Authority::LocalWeb => scope.local_settings.is_some() && trust.is_none(),
        Authority::Browser => scope.local_settings.is_some() == trust.is_some(),
        Authority::Local(_) | Authority::Trusted(_) => false,
    };
    if !valid_authority || !valid_token(&scope.pairing_code) {
        return Err(Error::Config("invalid web authority for listener".into()));
    }
    let store = persistence.as_ref().map(|p| p.store.clone()).or_else(|| {
        scope
            .local_settings
            .as_ref()
            .and_then(|local| local.store.clone())
    });
    if let Some(local) = &scope.local_settings {
        match (local.state_dir.as_deref(), store.as_ref()) {
            (Some(configured), Some(store))
                if store.directory() == Some(configured.canonicalize()?.as_path()) => {}
            (Some(_), _) => {
                return Err(Error::Denied(
                    "local web requires its existing configured owner Store",
                ))
            }
            (None, Some(store)) if store.directory().is_some() => {
                return Err(Error::Denied("local web State is disabled"))
            }
            _ => {}
        }
        if let (Some(provided), Some(retained)) = (&local.store, &store) {
            if provided.store_id()? != retained.store_id()? {
                return Err(Error::Denied(
                    "local web Store authority differs from current Session",
                ));
            }
        }
    }
    let resources = scope
        .local_settings
        .as_ref()
        .map(|settings| settings.resources.clone())
        .unwrap_or_default();
    #[cfg(feature = "surfaces")]
    let remote_workspace_router = scope
        .local_settings
        .as_ref()
        .and_then(|settings| settings.remote_workspace_router.clone());
    let ApplicationScope {
        workspace_options,
        browser,
        pairing_code,
        local_owner_uid,
        owned_sessions_only,
        authority,
        local_settings,
    } = scope;
    if let Some(uid) = local_owner_uid {
        if agent.actor().as_str() != format!("unix:{uid}") {
            return Err(Error::Denied(
                "local owner requires its verified Unix principal",
            ));
        }
    }
    let retry_config = config.or_else(|| {
        local_settings
            .as_ref()
            .map(|local| WebSession::policy(&local.file_config))
    });
    if let Some(config) = retry_config
        .as_deref()
        .filter(|c| !c.chat_budget.is_empty())
    {
        // Without a selected Session, only enabled State journals the first prompt.
        let store = store
            .as_ref()
            .filter(|_| {
                persistence.is_some()
                    || local_settings
                        .as_ref()
                        .is_some_and(|l| l.state_dir.is_some())
            })
            .ok_or(Error::Denied(
                "chat budgets require the SQLite Session owner",
            ))?;
        // Policy belongs to the live owner, not just the durable Store ID.
        if local_settings
            .as_ref()
            .and_then(|l| l.store.as_ref())
            .is_some_and(|s| !store.shares_owner(s))
            || persistence.as_ref().is_some_and(|p| {
                p.actor != *agent.actor() || !store.shares_owner(&p.handle.store())
            })
        {
            return Err(Error::Denied(
                "chat budgets require the same Session owner and principal",
            ));
        }
        store.ensure_chat_budgets(&config.chat_budget)?;
    }
    if agent.residence_lost() {
        return Err(Error::Unavailable(WORKER_LOST));
    }
    if persistence.is_none() && agent.is_journaled() && agent.session_executor().is_some() {
        return Err(Error::Denied(
            "Session worker requires the original web journal",
        ));
    }
    if let Some(p) = &mut persistence {
        let pre_dispatch = bind_web_retry(p, retry_config.as_deref())?;
        if let Some(policy) = pre_dispatch.filter(|_| owned_sessions_only) {
            agent.set_pre_dispatch_policy(policy)?;
        }
        p.apply(&mut agent)?;
    }
    let saved = persistence.as_ref().map(saved_selection).transpose()?;
    let turns = agent.turns().to_vec();
    let needs_reconciliation = agent.needs_reconciliation();
    let context_checkpoint = agent.history_state().summary.is_some();
    let context_blocks = agent.history_state().context_blocks;
    let actor = agent.actor().clone();
    let accounts = agent.provider_accounts();
    let identity = agent.default_identity().ok().or_else(|| {
        let settings = local_settings.as_ref()?;
        let name = settings
            .file_config
            .default_profile
            .as_ref()
            .unwrap_or(&settings.settings.profile_name);
        let profile = settings.profiles.get(name)?;
        let model = profile
            .model
            .clone()
            .or_else(|| profile.effective_models().into_iter().next())?;
        accounts
            .select(&actor, name, &model)
            .ok()
            .map(|selection| selection.identity().clone())
    });
    let visible = accounts
        .visible_accounts(&actor)?
        .into_iter()
        .map(AccountChoice::from)
        .collect();
    let private_actor = has_private_prompt_actor(
        store.as_ref(),
        local_settings.is_some() && !owned_sessions_only,
        saved.as_ref(),
    );
    let tools = agent.tool_specs().into_iter().map(|t| t.name).collect();
    let tool_host = agent.tool_execution_site().to_owned();
    #[cfg(feature = "surfaces")]
    let surfaces = workspace_options
        .map(|mut o| {
            o.actor = actor.as_str().to_owned();
            aw_surfaces::SurfaceHost::new(o)
                .map(Arc::new)
                .map_err(|e| Error::Config(e.to_string()))
        })
        .transpose()?;
    #[cfg(not(feature = "surfaces"))]
    let _ = workspace_options;

    let csp = CSP.to_string();
    #[cfg(feature = "surfaces")]
    let mut csp = csp;
    #[cfg(feature = "surfaces")]
    if let Some(host) = &surfaces {
        csp.push_str("; style-src-attr 'unsafe-inline'; frame-src");
        if host.sites().is_empty() {
            csp.push_str(" 'none'");
        } else {
            for site in host.sites() {
                csp.push(' ');
                csp.push_str(&site.origin());
            }
        }
    }
    let (event_tx, _) = broadcast::channel(128);
    let mut auth = Auth {
        pairing_hash: hash(pairing_code.as_bytes()),
        pairing_expires: Instant::now() + PAIR_TTL,
        used: false,
        cookie_hash: None,
        sibling_cookie_hashes: Vec::new(),
        invite: None,
        invite_issuances: Vec::new(),
        session_expires: None,
        failures: Vec::new(),
        devices: Vec::new(),
    };
    let trust = if let Some((trust, reset)) = trust {
        if reset {
            trust.forget()?;
        } else {
            trust.restore(&mut auth)?;
        }
        Some(trust)
    } else {
        None
    };
    let state = AppState(
        Arc::new(AppInner {
            local_owner_uid,
            #[cfg(target_os = "linux")]
            local_control: Arc::default(),
            #[cfg(target_os = "linux")]
            local_control_retired: CancellationToken::new(),
            owned_sessions_only,
            browser,
            trust,
            auth: Mutex::new(auth),
            session: Arc::new(Session {
                #[cfg(target_os = "linux")]
                opening_account: if !owned_sessions_only
                    && persistence.is_some()
                    && (local_owner_uid.is_some() || local_settings.is_some())
                {
                    agent.default_selection().ok()
                } else {
                    None
                },
                agent: Arc::new(tokio::sync::Mutex::new(agent)),
                persistence: Mutex::new(persistence),
                web_actor: Mutex::new(None),
                #[cfg(target_os = "linux")]
                side_slot: Arc::new(Semaphore::new(1)),
                store,
                admission: tokio::sync::Mutex::new(()),
                accounts,
                actor,
                events: event_tx,
                state: Mutex::new(SessionState {
                    #[cfg(all(feature = "surfaces", target_os = "linux"))]
                    files: Default::default(),
                    snapshot: Snapshot {
                        instance: random_token()?,
                        sequence: 0,
                        revision: 0,
                        model: identity
                            .as_ref()
                            .map(|i| i.model.clone())
                            .unwrap_or_default(),
                        profile: identity
                            .as_ref()
                            .map(|i| i.account_id.clone())
                            .unwrap_or_default(),
                        turns,
                        pending: None,
                        busy: false,
                        prompt_attachments: private_actor && cfg!(feature = "prompt-media"),
                        structured_answers: private_actor && cfg!(feature = "structured-output"),
                        followup_queue: private_actor,
                        last_error: None,
                        identity,
                        accounts: visible,
                        tools,
                        tool_host,
                        needs_reconciliation,
                        saved,
                        context_checkpoint,
                        context_blocks,
                        resources,
                        recovery_hints: Vec::new(),
                    },
                    next_run: 1,
                    worker_lost: false,
                    draft_agent: None,
                    running: None,
                    receipts: BTreeMap::new(),
                    completions: BTreeMap::new(),
                }),
            }),
            shutdown: CancellationToken::new(),
            event_slots: Arc::new(Semaphore::new(MAX_EVENT_CLIENTS)),
            branch_read_slots: Arc::new(Semaphore::new(4)),
            #[cfg(feature = "surfaces")]
            surfaces,
            #[cfg(feature = "surfaces")]
            surface_slots: Arc::new(Semaphore::new(4)),
            #[cfg(feature = "surfaces")]
            remote_workspace_router,
            csp,
            context_job: Mutex::new(None),
            context_recipients: Mutex::new(BTreeMap::new()),
            local_settings: local_settings.map(|value| Mutex::new(value.into())),
            retry_config,
            chatgpt_setup: Mutex::new(None),
            delegation: Mutex::new(delegation::Registry::default()),
            #[cfg(feature = "surfaces")]
            dock: Mutex::new(dock::Registry::default()),
        }),
        authority,
    );
    let submit_route = post(prompt).layer(DefaultBodyLimit::max(prompt_input::BODY_LIMIT));
    let router=Router::new()
        .route("/",get(index))
        .route("/theme-bootstrap.js", get(theme_bootstrap_script))
        .route("/theme-bootstrap.css", get(theme_bootstrap_styles))
        .route("/app.js",get(script))
        .route("/chunk-code-surface.js", get(code_surface_chunk))
        .route("/chunk-multiplayer.js", get(multiplayer_chunk))
        .route("/abird-round-trip-mark.svg", get(brand_mark))
        .route("/model.js",get(model_script))
        .route("/settings.js",get(settings_script))
        .route("/context-flow.js",get(context_flow::script))
        .route("/api/context/recipients",get(context_flow::recipients))
        .route("/api/context/recovery",get(context_flow::recovery))
        .route("/api/context/action",post(context_flow::action))
        .route("/api/context/cancel",post(context_flow::cancel_job))
        .route("/style.css",get(styles))
        .route("/workspace.js",get(workspace::script))
        .route("/workspace-sidebars.js",get(workspace_sidebars_script))
        .route("/workspace-model.js",get(workspace::model))
        .route("/workspace.css",get(workspace::styles))
        .route("/api/workspace",get(workspace::capabilities))
        .route("/api/workspace/action",post(workspace::action))
        .route("/api/workspace/target/capabilities",post(workspace::remote_capabilities))
        .route("/api/workspace/target/action",post(workspace::remote_action))
        .route("/api/settings",get(settings_view))
        .route("/api/settings/profile",post(settings_profile))
        .route("/api/settings/model",post(settings_model))
        .route("/api/settings/catalog",post(settings_catalog))
        .route("/api/settings/profile/remove",post(settings_profile_remove))
        .route("/api/settings/default",post(settings_default))
        .route("/api/settings/ui",post(settings_ui))
        .route("/api/settings/chatgpt/start", post(settings_chatgpt_start))
        .route("/api/settings/chatgpt/status", get(settings_chatgpt_status))
        .route("/api/settings/chatgpt/cancel", post(settings_chatgpt_cancel))
        .route("/api/settings/chatgpt/finish", post(settings_chatgpt_finish))
        .route("/healthz",get(||async {Json(serde_json::json!({"service":"aw","phase":7,"version":env!("CARGO_PKG_VERSION")}))}))
        .route("/api/pair",post(pair))
        .route("/api/browser/devices", get(devices::list).post(devices::change))
        .route("/api/browser/invite",post(browser_invite))
        .route("/api/browser/invite/revoke",post(revoke_browser_invite))
        .route("/api/session",get(snapshot))
        .route("/api/accounts",get(self::accounts))
        .route("/api/sessions",get(session_list))
        .route("/api/agent-view",post(agent_view::read))
        .route("/api/branches",get(branch_list))
        .route("/api/tree",get(tree_view))
        .route("/api/usage",get(stored_usage))
        .route("/api/export",get(export_view))
        .route("/api/session/open",post(open_session))
        .route("/api/fork",post(fork_session))
        .route("/api/checkpoint",post(checkpoint))
        .route("/api/acknowledge",post(acknowledge))
        .route("/api/events",get(events))
        .route("/api/prompts",submit_route)
        .route("/api/prompts/receipt",post(prompt_receipt))
        .route("/api/prompts/history",post(prompt_history::read))
        .route("/api/cancel",post(cancel))
        .route("/api/reset",post(reset))
        .route("/api/logout",post(logout));
    #[cfg(all(feature = "surfaces", target_os = "linux"))]
    let router = router
        .route("/api/workspace/files", post(workspace::files::activity))
        .route(
            "/api/workspace/file-history",
            post(workspace::files::history),
        );
    #[cfg(feature = "prompt-media")]
    let router = router.route(
        "/api/prompts/attachment",
        post(prompt_attachments::download),
    );
    #[cfg(target_os = "linux")]
    let router = router
        .route("/api/prompts/side", post(side::handle))
        .route("/api/prompts/approval", post(approval::handle))
        .route("/api/prompts/steer", post(composer_input::steer))
        .route("/api/prompts/followup", post(composer_input::followup))
        .route("/api/prompts/queue", post(followup_queue::handle))
        .route(
            "/api/prompts/question",
            post(composer_input::question::handle),
        );
    #[cfg(feature = "surfaces")]
    let router = router
        .route("/api/workspace/git-snapshot", post(workspace::git_snapshot))
        .route("/api/dock/register", post(dock::register))
        .route("/api/dock/prepare", post(dock::prepare))
        .route("/api/dock/prepare-review", post(dock::prepare_review))
        .route("/api/dock/inspect", post(dock::inspect))
        .route("/api/dock/accept", post(dock::accept))
        .route("/api/dock/decline", post(dock::decline))
        .route("/api/dock/confirm", post(dock::confirm))
        .route("/api/dock/heartbeat", post(dock::heartbeat))
        .route("/api/dock/retire", post(dock::retire))
        .route("/api/dock/status", post(dock::status))
        .route("/api/dock/release", post(dock::release))
        .route("/api/dock/cancel", post(dock::cancel));
    let router = router
        .layer(DefaultBodyLimit::max(API_BODY_LIMIT))
        .layer(middleware::from_fn_with_state(state.clone(), boundary));
    Ok((router, state))
}
async fn index(Extension(app): Extension<AppState>) -> ApiResult<Response> {
    let template = include_str!("../web/dist/index.html");
    if !template.contains(STYLE_NONCE_PLACEHOLDER) {
        return Err(ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "browser style nonce template unavailable",
        ));
    }
    let nonce = random_token().map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "secure randomness unavailable",
        )
    })?;
    let mut html = template.replace(STYLE_NONCE_PLACEHOLDER, &nonce);
    if app.0.trust.is_some() {
        html = html.replace(
            "</head>",
            r#"<meta name="aw-trusted-browser" content="true"></head>"#,
        );
    }
    let mut response = Html(html).into_response();
    response.extensions_mut().insert(HtmlStyleNonce(nonce));
    Ok(response)
}
async fn theme_bootstrap_script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../web/dist/theme-bootstrap.js"),
    )
}
async fn theme_bootstrap_styles() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../web/dist/theme-bootstrap.css"),
    )
}
async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../web/dist/app.js"),
    )
}
async fn code_surface_chunk() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../web/dist/chunk-code-surface.js"),
    )
}
async fn multiplayer_chunk() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../web/dist/chunk-multiplayer.js"),
    )
}

async fn brand_mark() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "image/svg+xml")],
        include_str!("../web/dist/abird-round-trip-mark.svg"),
    )
}
async fn model_script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../web/model.js"),
    )
}
async fn settings_script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../web/settings.js"),
    )
}
async fn workspace_sidebars_script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../web/workspace-sidebars.js"),
    )
}
async fn styles() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../web/dist/style.css"),
    )
}

async fn boundary(State(app): State<AppState>, mut request: Request, next: Next) -> Response {
    let checked = check_boundary(&app, &request);
    let mut policy = app.0.csp.clone();
    let mut response = match checked {
        Ok((site, authority)) => {
            request
                .extensions_mut()
                .insert(AppState(app.0.clone(), authority));
            request.extensions_mut().insert(site);
            next.run(request).await
        }
        Err(ApiError(StatusCode::FORBIDDEN, origin::UNKNOWN_HOST))
            if request.method() == Method::GET && request.uri().path() == "/" =>
        {
            let help = if app.0.trust.is_some() {
                "Open the HTTPS URL printed by aw."
            } else {
                origin::HOST_HELP
            };
            (StatusCode::FORBIDDEN, help).into_response()
        }
        Err(e) => e.into_response(),
    };
    if let Some(HtmlStyleNonce(nonce)) = response.extensions_mut().remove::<HtmlStyleNonce>() {
        policy = policy.replacen(
            "style-src 'self'",
            &format!("style-src 'self' 'nonce-{nonce}'"),
            1,
        );
    }
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_str(&policy).unwrap_or_else(|_| HeaderValue::from_static(CSP)),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        "permissions-policy",
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    );
    response
}
fn check_http_metadata<'a>(
    app: &'a AppState,
    request: &'a Request,
) -> ApiResult<&'a Arc<BrowserOrigin>> {
    let h = request.headers();
    let site = app.0.browser.select(request)?;
    let authority = site.authority.as_str();
    let scheme = if app.0.trust.is_some() {
        "https"
    } else {
        "http"
    };
    if request.uri().scheme_str().is_some_and(|s| s != scheme) {
        return Err(ApiError(StatusCode::FORBIDDEN, "unrecognized scheme"));
    }
    if let Some(a) = request.uri().authority() {
        if a.as_str() != authority {
            return Err(ApiError(StatusCode::FORBIDDEN, "unrecognized authority"));
        }
    }
    let origin = h
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix(scheme)?.strip_prefix("://"));
    if h.get_all(header::ORIGIN).iter().count() > 1
        || (h.contains_key(header::ORIGIN) && origin != Some(authority))
    {
        return Err(ApiError(StatusCode::FORBIDDEN, "origin denied"));
    }
    if h.get("sec-fetch-site").and_then(|v| v.to_str().ok()) == Some("cross-site") {
        return Err(ApiError(StatusCode::FORBIDDEN, "cross-site request denied"));
    }
    if request.uri().path().starts_with("/api/")
        && request.method() != Method::GET
        && (origin != Some(authority)
            || h.get_all(header::CONTENT_TYPE).iter().count() != 1
            || !safe_json(h))
    {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "same-origin JSON request required",
        ));
    }
    Ok(site)
}
fn check_boundary(app: &AppState, request: &Request) -> ApiResult<(Arc<BrowserOrigin>, Authority)> {
    let site = check_http_metadata(app, request)?;
    let path = request.uri().path();
    let authority = if path.starts_with("/api/")
        && path != "/api/pair"
        && matches!(app.1, Authority::Browser)
    {
        browser_authority(app, request.headers(), site).ok_or(ApiError(
            StatusCode::UNAUTHORIZED,
            "pair this browser first",
        ))?
    } else {
        app.1
    };
    Ok((site.clone(), authority))
}
fn session_cookie(
    app: &AppState,
    site: &BrowserOrigin,
    token: &str,
    lifetime: u64,
) -> ApiResult<HeaderValue> {
    let secure = if app.0.trust.is_some() {
        "; Secure"
    } else {
        ""
    };
    HeaderValue::from_str(&format!(
        "{}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={lifetime}{secure}",
        site.cookie_name,
    ))
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "cannot set browser cookie",
        )
    })
}

fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut found = None;
    for header in headers.get_all(header::COOKIE).iter() {
        for part in header.to_str().ok()?.split(';') {
            let (k, v) = part.trim().split_once('=')?;
            if k == name {
                if found.is_some() {
                    return None;
                }
                found = Some(v);
            }
        }
    }
    found
}
#[cfg(all(feature = "team", target_os = "linux"))]
fn authenticated(app: &AppState, headers: &HeaderMap, site: &BrowserOrigin) -> bool {
    browser_authority(app, headers, site).is_some()
}

fn browser_authority(
    app: &AppState,
    headers: &HeaderMap,
    site: &BrowserOrigin,
) -> Option<Authority> {
    if app.0.shutdown.is_cancelled() {
        return None;
    }
    let token = cookie_value(headers, &site.cookie_name).filter(|t| valid_token(t))?;
    let digest = site.cookie_hash(token);
    let mut auth = lock(&app.0.auth);
    if let Some(trust) = &app.0.trust {
        return trust.authenticate(&mut auth, &digest);
    }
    if !auth_alive_at(&auth) {
        return None;
    }
    let primary = auth
        .cookie_hash
        .is_some_and(|h| bool::from(h.ct_eq(&digest)));
    // Bound the entire set and always compare each active sibling cookie.
    let sibling = auth
        .sibling_cookie_hashes
        .iter()
        .fold(false, |accepted, h| accepted | bool::from(h.ct_eq(&digest)));
    (primary | sibling).then_some(Authority::Browser)
}

fn auth_alive_at(auth: &Auth) -> bool {
    auth.active_devices() != 0
        || (auth.cookie_hash.is_some() && auth.session_expires.is_some_and(|t| Instant::now() < t))
}
fn auth_alive(app: &AppState) -> bool {
    if app.0.shutdown.is_cancelled() {
        return false;
    }
    match app.1 {
        Authority::Browser => auth_alive_at(&lock(&app.0.auth)),
        Authority::Trusted(_) => lock(&app.0.auth).expires_for(app.1).is_some(),
        Authority::Local(uid) => app.0.local_owner_uid == Some(uid),
        Authority::LocalWeb => true,
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BrowserInvite {
    #[serde(default)]
    trust: bool,
}

fn check_invite_access(app: &AppState, trust: bool) -> ApiResult<()> {
    if matches!(app.1, Authority::Browser | Authority::Trusted(_)) && app.0.trust.is_some() == trust
    {
        Ok(())
    } else {
        Err(ApiError(
            StatusCode::FORBIDDEN,
            "invitation must match the authenticated browser role",
        ))
    }
}

/// Explicit user-authorized second-browser invitation. The random code is
/// shown only to the already authenticated owner; never placed in a URL,
/// response cookie, journal, log or saved State. It adds a same-principal
/// browser cookie, not an Actor, Session, provider or File-root grant.
async fn browser_invite(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<BrowserInvite>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Response> {
    let Json(cmd) = payload.map_err(|_| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "invalid browser invitation request",
        )
    })?;
    check_invite_access(&app, cmd.trust)?;
    let code = random_token().map_err(|_| {
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "browser invitation randomness unavailable",
        )
    })?;
    let mut auth = lock(&app.0.auth);
    let now = Instant::now();
    auth.invite_issuances
        .retain(|issued| now.duration_since(*issued) < Duration::from_secs(60));
    if !auth.used || !auth_alive_at(&auth) {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "owner pairing has expired",
        ));
    }
    let count = if cmd.trust {
        auth.active_devices()
    } else {
        auth.sibling_cookie_hashes.len() + 1
    };
    if count >= MAX_OWNER_BROWSER_SESSIONS
        || auth.invite_issuances.len() >= MAX_BROWSER_INVITES_PER_MINUTE
    {
        return Err(ApiError(
            StatusCode::TOO_MANY_REQUESTS,
            "browser pairing limit reached",
        ));
    }
    let remaining = auth
        .expires_for(app.1)
        .ok_or(ApiError(StatusCode::UNAUTHORIZED, "owner pairing expired"))?
        .saturating_duration_since(now);
    let lifetime = remaining.min(PAIR_TTL);
    if lifetime.is_zero() {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "owner pairing has expired",
        ));
    }
    // Only the newest explicit invitation can be used. Rotating a code
    // revokes the older still-unconsumed code without touching existing tabs.
    let id = getrandom::u64().map_err(|_| {
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "invitation identity randomness unavailable",
        )
    })?;
    auth.invite = Some(PendingInvite {
        hash: hash(code.as_bytes()),
        expires: now + lifetime,
        issuer: app.1,
        id,
    });
    auth.invite_issuances.push(now);
    if cmd.trust {
        devices::changed(&app);
    }
    let mut response = serde_json::json!({
        "code":code,
        "expires_in_seconds":lifetime.as_secs(),
        "role":if cmd.trust {"trusted_owner_browser"} else {"same_owner_browser"},
        "max_browsers":MAX_OWNER_BROWSER_SESSIONS,
    });
    if cmd.trust {
        response["invite_id"] = id.to_string().into();
    }
    Ok(Json(response).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RevokeInvite {
    #[serde(default)]
    trust: bool,
    invite_id: Option<String>,
}

/// Explicitly invalidate an unused secondary-browser invitation. Hiding a
/// code in the UI must not leave a still-valid invisible owner access token.
async fn revoke_browser_invite(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<RevokeInvite>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Response> {
    let Json(cmd) = payload.map_err(|_| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "invalid invitation revocation request",
        )
    })?;
    check_invite_access(&app, cmd.trust)?;
    let mut auth = lock(&app.0.auth);
    if !auth.used || auth.expires_for(app.1).is_none() {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "owner pairing expired"));
    }
    if cmd.trust
        && auth
            .invite
            .as_ref()
            .is_none_or(|i| Some(i.id.to_string()) != cmd.invite_id)
    {
        return Err(ApiError(StatusCode::CONFLICT, "invitation already changed"));
    }
    auth.invite = None;
    if cmd.trust {
        devices::changed(&app);
    }
    Ok(Json(serde_json::json!({"revoked":true})).into_response())
}

async fn pair(
    Extension(app): Extension<AppState>,
    Extension(site): Extension<Arc<BrowserOrigin>>,
    payload: std::result::Result<Json<PairCommand>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Response> {
    if matches!(app.1, Authority::LocalWeb) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "local single-user web does not use pairing",
        ));
    }
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid pairing request"))?;
    if command.trust != app.0.trust.is_some() || (!command.trust && command.name.is_some()) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "pairing must match the browser access mode",
        ));
    }
    let mut auth = lock(&app.0.auth);
    let now = Instant::now();
    auth.failures
        .retain(|t| now.duration_since(*t) < Duration::from_secs(60));
    if auth.failures.len() >= 10 {
        return Err(ApiError(
            StatusCode::TOO_MANY_REQUESTS,
            "too many pairing attempts; wait one minute",
        ));
    }
    // One use of the original operator-visible code. Additional browsers
    // require a newly issued explicit invitation from an existing owner
    // browser. Only temporary siblings share expiry and global logout.
    let digest = valid_token(&command.code).then(|| hash(command.code.as_bytes()));
    let initial = digest.is_some_and(|candidate| {
        !auth.used && now < auth.pairing_expires && bool::from(auth.pairing_hash.ct_eq(&candidate))
    });
    let invited = digest.is_some_and(|candidate| {
        auth.used
            && auth_alive_at(&auth)
            && auth.sibling_cookie_hashes.len() + 1 < MAX_OWNER_BROWSER_SESSIONS
            && auth
                .live_invite()
                .is_some_and(|invite| bool::from(invite.hash.ct_eq(&candidate)))
    });
    if !initial && !invited {
        auth.failures.push(now);
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            if app.0.trust.is_some() {
                "code invalid, used or expired; request a new code from a trusted browser"
            } else {
                "pairing code invalid, used or expired; request a new explicit invitation"
            },
        ));
    }
    let token = random_token().map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "secure randomness unavailable",
        )
    })?;
    let digest = site.cookie_hash(&token);
    let seconds_left = if let Some(trust) = &app.0.trust {
        trust.enroll(&mut auth, command.name, digest)?;
        devices::changed(&app);
        trusted::TTL
    } else {
        if initial {
            auth.used = true;
            auth.cookie_hash = Some(digest);
            auth.session_expires = Some(now + SESSION_TTL);
        } else {
            auth.invite = None;
            auth.sibling_cookie_hashes.push(digest);
        }
        auth.session_expires
            .expect("paired owner has expiry")
            .saturating_duration_since(now)
            .as_secs()
            .max(1)
    };

    let mut response = Json(serde_json::json!({
        "paired":true, "same_owner":true, "secondary_browser":invited
    }))
    .into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        session_cookie(&app, &site, &token, seconds_left)?,
    );
    Ok(response)
}

fn require_owner_settings(app: &AppState) -> ApiResult<()> {
    if matches!(app.1, Authority::LocalWeb)
        || (matches!(app.1, Authority::Trusted(_)) && auth_alive(app))
    {
        Ok(())
    } else {
        Err(ApiError(
            StatusCode::FORBIDDEN,
            "settings require a local or trusted owner browser",
        ))
    }
}

fn local_settings_guard(
    app: &AppState,
) -> ApiResult<std::sync::MutexGuard<'_, LocalSettingsState>> {
    require_owner_settings(app)?;
    let settings = app.0.local_settings.as_ref().ok_or(ApiError(
        StatusCode::FORBIDDEN,
        "local settings are unavailable",
    ))?;
    settings
        .lock()
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "settings unavailable"))
}

fn publish_local_file_config(
    settings: &mut LocalSettingsState,
    next: config::FileConfig,
) -> ApiResult<()> {
    publish_connection(settings, next, None)
}

fn publish_connection(
    settings: &mut LocalSettingsState,
    next: config::FileConfig,
    key: Option<&crate::connection_keys::ApiKey>,
) -> ApiResult<()> {
    let committed = crate::connection_keys::save_changes(
        settings.config_path.as_deref(),
        &settings.file_config,
        &next,
        key,
    )
    .map_err(api_error)?;
    settings.file_config = committed;
    settings.profiles = settings.file_config.connections();
    Ok(())
}

fn settings_projection(settings: &LocalSettingsState) -> SettingsView {
    let mut profiles = settings
        .profiles
        .iter()
        .map(|(name, profile)| SettingsProfileView {
            name: name.clone(),
            dialect: profile.adapter().dialect,
            local: profile
                .model
                .as_deref()
                .and_then(|id| profile.resolve_model(id).ok()),
            stored_key: profile.api_key_id.is_some(),
            credential_available: crate::connection_keys::available(name, profile),
            profile: {
                let mut view = profile.clone();
                view.api_key_id = None;
                view
            },
            builtin: config::Preset::named(name).is_some()
                && !settings.file_config.profiles.contains_key(name),
            is_default: settings.file_config.default_profile.as_deref() == Some(name.as_str()),
        })
        .collect::<Vec<_>>();
    profiles.sort_by(|a, b| a.name.cmp(&b.name));
    use config::ProviderKind::*;
    SettingsView {
        dialects: [
            Openai,
            OpenaiText,
            OpenaiResponses,
            Anthropic,
            Azure,
            Gemini,
            Ollama,
        ]
        .into_iter()
        .map(|kind| (kind, config::Dialect::for_api(kind)))
        .collect(),
        profiles,
        default_profile: settings.file_config.default_profile.clone(),
        config_path: settings
            .config_path
            .clone()
            .or_else(config::default_config_path)
            .map(|path| path.display().to_string()),
        ui: config::UiConfig {
            terminal_shell: None,
            terminal: Default::default(),
            ..settings.file_config.ui.clone()
        },
        local_single_user: true,
        notice: None,
    }
}

fn refresh_profile_projection(app: &AppState) -> ApiResult<()> {
    let (visible, identity) = {
        let settings = local_settings_guard(app)?;
        let visible = app
            .0
            .session
            .accounts
            .visible_accounts(&app.0.session.actor)
            .map_err(api_error)?;
        let selected = settings
            .file_config
            .default_profile
            .as_ref()
            .and_then(|name| settings.profiles.get(name).map(|profile| (name, profile)))
            .and_then(|(name, profile)| {
                profile.model.clone().and_then(|model| {
                    app.0
                        .session
                        .accounts
                        .select(&app.0.session.actor, name, &model)
                        .ok()
                        .map(|selection| selection.identity().clone())
                })
            });
        (visible, selected)
    };
    let mut state = lock(&app.0.session.state);
    state.snapshot.accounts = visible.into_iter().map(AccountChoice::from).collect();
    state.snapshot.profile = identity
        .as_ref()
        .map(|i| i.account_id.clone())
        .unwrap_or_default();
    state.snapshot.model = identity
        .as_ref()
        .map(|i| i.model.clone())
        .unwrap_or_default();
    state.snapshot.identity = identity;
    state.snapshot.revision = state.snapshot.revision.saturating_add(1);
    let revision = state.snapshot.revision;
    let event = wire(
        &mut state.snapshot,
        "changed",
        serde_json::json!({"revision":revision,"settings":true}),
    );
    let _ = app.0.session.events.send(event);
    Ok(())
}

fn settings_idle(app: &AppState) -> ApiResult<()> {
    if lock(&app.0.session.state).running.is_some()
        || lock(&app.0.context_job)
            .as_ref()
            .is_some_and(|job| job.result.is_none())
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "model/context work is active; wait for it to settle before changing settings",
        ));
    }
    Ok(())
}

fn chatgpt_setup_projection(app: &AppState) -> ApiResult<Option<ChatGptSetupState>> {
    require_owner_settings(app)?;
    Ok(lock(&app.0.chatgpt_setup).clone())
}

async fn settings_chatgpt_status(
    Extension(app): Extension<AppState>,
) -> ApiResult<Json<serde_json::Value>> {
    Ok(Json(serde_json::json!({
        "setup": chatgpt_setup_projection(&app)?
    })))
}

async fn settings_chatgpt_start(
    Extension(app): Extension<AppState>,
) -> ApiResult<Json<serde_json::Value>> {
    require_owner_settings(&app)?;
    settings_idle(&app)?;

    #[cfg(not(feature = "oidc"))]
    {
        let _ = app;
        return Err(ApiError(
            StatusCode::NOT_IMPLEMENTED,
            "this build disabled Sign in with ChatGPT",
        ));
    }

    #[cfg(feature = "oidc")]
    {
        let (_state_dir, actor, profile_name, host_id, referenced_connectors) = {
            let mut settings = local_settings_guard(&app)?;
            let state_dir = settings.state_dir.clone().ok_or(ApiError(
                StatusCode::BAD_REQUEST,
                "Sign in with ChatGPT requires durable local state",
            ))?;
            let actor = crate::sessions::actor(&settings.context, false).map_err(api_error)?;
            let base = "chatgpt";
            let mut name = base.to_owned();
            for suffix in 2..=99 {
                if !settings.profiles.contains_key(&name) {
                    break;
                }
                name = format!("{base}-{suffix}");
            }
            let generated = crate::oidc_flow::new_chatgpt_host_id().map_err(api_error)?;
            let (committed, host_id) = config::mutate(settings.config_path.as_deref(), |cfg| {
                if let Some(host_id) = cfg.chatgpt_host_id.clone() {
                    config::validate_oauth_host_id(&host_id)?;
                    Ok(host_id)
                } else {
                    cfg.chatgpt_host_id = Some(generated.clone());
                    Ok(generated.clone())
                }
            })
            .map_err(api_error)?;
            settings.file_config = committed;
            crate::connection_keys::bind(&mut settings.file_config);
            settings.profiles = settings.file_config.connections();
            let referenced_connectors = settings
                .file_config
                .profiles
                .values()
                .filter_map(|profile| profile.oauth_connector.clone())
                .collect::<std::collections::BTreeSet<_>>();
            (state_dir, actor, name, host_id, referenced_connectors)
        };

        let previous_setup = { lock(&app.0.chatgpt_setup).clone() };
        if let Some(previous) = previous_setup {
            if matches!(previous.status.as_str(), "starting" | "waiting") {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "a ChatGPT sign-in is already pending",
                ));
            }
            if previous.status == "ready" {
                previous.cancel.cancel();
                if let Ok(store) = current_store(&app) {
                    let _ = crate::oidc_flow::chatgpt_plan_disconnect(
                        &store,
                        &actor,
                        &previous.connector_id,
                    )
                    .await;
                }
            }
        }

        let store = current_store(&app)?;
        crate::oidc_flow::chatgpt_plan_cleanup_unreferenced(&store, &actor, &referenced_connectors)
            .await
            .map_err(api_error)?;

        let operation = random_token().map_err(api_error)?;
        let operation_id = format!("chatgpt-{}", &operation[..16]);
        let connector_id = format!("chatgpt-{}", &operation[16..32]);
        let setup_cancel = CancellationToken::new();
        *lock(&app.0.chatgpt_setup) = Some(ChatGptSetupState {
            operation_id: operation_id.clone(),
            profile_name: profile_name.clone(),
            host_id: host_id.clone(),
            connector_id: connector_id.clone(),
            status: "starting".into(),
            authorization_url: None,
            models: Vec::new(),
            error: None,
            cancel: setup_cancel.clone(),
        });

        let task_app = app.clone();
        let task_operation = operation_id.clone();
        let task_connector = connector_id.clone();
        let (url_tx, url_rx) = tokio::sync::oneshot::channel::<String>();
        tokio::spawn(async move {
            let authorize = crate::oidc_flow::chatgpt_plan_authorize(
                &store,
                &actor,
                &task_connector,
                &host_id,
                SocketAddr::from(([127, 0, 0, 1], 0)),
                Duration::from_secs(300),
                move |url| {
                    let _ = url_tx.send(url.to_owned());
                },
            );
            let result = tokio::select! {
                biased;
                result = authorize => Some(result),
                _ = setup_cancel.cancelled() => None,
            };
            let Some(result) = result else {
                return;
            };

            match result {
                Ok(_) => {
                    if setup_cancel.is_cancelled() {
                        let _ = crate::oidc_flow::chatgpt_plan_disconnect(
                            &store,
                            &actor,
                            &task_connector,
                        )
                        .await;
                        return;
                    }
                    let model_result = tokio::select! {
                        biased;
                        result = crate::oidc_flow::chatgpt_plan_models(&store, &actor, &task_connector) => Some(result),
                        _ = setup_cancel.cancelled() => None,
                    };
                    let Some(model_result) = model_result else {
                        let _ = crate::oidc_flow::chatgpt_plan_disconnect(
                            &store,
                            &actor,
                            &task_connector,
                        )
                        .await;
                        return;
                    };
                    match model_result {
                        Ok(models) => {
                            if setup_cancel.is_cancelled() {
                                let _ = crate::oidc_flow::chatgpt_plan_disconnect(
                                    &store,
                                    &actor,
                                    &task_connector,
                                )
                                .await;
                                return;
                            }
                            {
                                let mut slot = lock(&task_app.0.chatgpt_setup);
                                if let Some(setup) = slot
                                    .as_mut()
                                    .filter(|setup| setup.operation_id == task_operation)
                                {
                                    setup.models = models
                                        .into_iter()
                                        .map(|model| ChatGptSetupModel {
                                            slug: model.slug,
                                            display_name: model.display_name,
                                        })
                                        .collect();
                                    setup.status = "ready".into();
                                    setup.error = None;
                                }
                            }
                            tokio::select! {
                                _ = tokio::time::sleep(Duration::from_secs(600)) => {}
                                _ = setup_cancel.cancelled() => return,
                            }
                            let should_expire = lock(&task_app.0.chatgpt_setup)
                                .as_ref()
                                .is_some_and(|setup| {
                                    setup.operation_id == task_operation && setup.status == "ready"
                                });
                            if should_expire {
                                let cleanup = crate::oidc_flow::chatgpt_plan_disconnect(
                                    &store,
                                    &actor,
                                    &task_connector,
                                )
                                .await;
                                let mut slot = lock(&task_app.0.chatgpt_setup);
                                if let Some(setup) = slot
                                    .as_mut()
                                    .filter(|setup| setup.operation_id == task_operation)
                                {
                                    setup.models.clear();
                                    setup.authorization_url = None;
                                    match cleanup {
                                        Ok(remote) => {
                                            setup.status = "expired".into();
                                            setup.error = (!remote).then(|| {
                                                "ChatGPT setup expired; local credentials were cleared, but remote revocation was not confirmed.".into()
                                            });
                                        }
                                        Err(error) => {
                                            setup.status = "failed".into();
                                            setup.error = Some(format!(
                                                "ChatGPT setup expired but local credential cleanup failed: {error}"
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                        Err(error) => {
                            let _ = crate::oidc_flow::chatgpt_plan_disconnect(
                                &store,
                                &actor,
                                &task_connector,
                            )
                            .await;
                            let mut slot = lock(&task_app.0.chatgpt_setup);
                            if let Some(setup) = slot
                                .as_mut()
                                .filter(|setup| setup.operation_id == task_operation)
                            {
                                setup.status = "failed".into();
                                setup.error = Some(error.to_string());
                            }
                        }
                    }
                }
                Err(error) => {
                    let mut slot = lock(&task_app.0.chatgpt_setup);
                    if let Some(setup) = slot
                        .as_mut()
                        .filter(|setup| setup.operation_id == task_operation)
                    {
                        setup.status = "failed".into();
                        setup.error = Some(error.to_string());
                    }
                }
            }
        });

        let authorization_url = tokio::time::timeout(Duration::from_secs(5), url_rx)
            .await
            .map_err(|_| {
                ApiError(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "ChatGPT sign-in did not initialize",
                )
            })?
            .map_err(|_| {
                ApiError(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "ChatGPT sign-in failed before authorization",
                )
            })?;
        {
            let mut slot = lock(&app.0.chatgpt_setup);
            if let Some(setup) = slot
                .as_mut()
                .filter(|setup| setup.operation_id == operation_id)
            {
                setup.authorization_url = Some(authorization_url.clone());
                setup.status = "waiting".into();
            }
        }
        Ok(Json(serde_json::json!({
            "operation_id": operation_id,
            "authorization_url": authorization_url
        })))
    }
}

async fn settings_chatgpt_cancel(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<
        Json<ChatGptSetupCommand>,
        axum::extract::rejection::JsonRejection,
    >,
) -> ApiResult<Json<serde_json::Value>> {
    require_owner_settings(&app)?;
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid ChatGPT setup request"))?;
    let (setup, connector_exists) = {
        let mut slot = lock(&app.0.chatgpt_setup);
        let setup = slot
            .as_mut()
            .filter(|setup| setup.operation_id == command.operation_id)
            .ok_or(ApiError(StatusCode::CONFLICT, "ChatGPT setup is stale"))?;
        if setup.status == "configured" {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "configured ChatGPT accounts are managed as provider profiles",
            ));
        }
        let connector_exists = setup.status == "ready";
        setup.cancel.cancel();
        setup.status = "cancelled".into();
        setup.authorization_url = None;
        setup.models.clear();
        (setup.clone(), connector_exists)
    };

    #[cfg(feature = "oidc")]
    let remote_revocation_confirmed: Option<bool> = {
        let (state_dir, actor) = {
            let settings = local_settings_guard(&app)?;
            (
                settings.state_dir.clone(),
                crate::sessions::actor(&settings.context, false).map_err(api_error)?,
            )
        };
        if connector_exists {
            let _path = state_dir.ok_or(ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "ChatGPT setup lost its durable state directory",
            ))?;
            let store = current_store(&app)?;
            Some(
                crate::oidc_flow::chatgpt_plan_disconnect(&store, &actor, &setup.connector_id)
                    .await
                    .map_err(api_error)?,
            )
        } else {
            // If cancellation won before connector creation, the background
            // task observes the shared token. If OAuth completed at the same
            // boundary, that task disconnects before returning.
            None
        }
    };
    #[cfg(not(feature = "oidc"))]
    let remote_revocation_confirmed: Option<bool> = {
        let _ = (&setup, connector_exists);
        None
    };

    Ok(Json(serde_json::json!({
        "cancelled": true,
        "remote_revocation_confirmed": remote_revocation_confirmed
    })))
}

async fn settings_chatgpt_finish(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<
        Json<ChatGptSetupCommand>,
        axum::extract::rejection::JsonRejection,
    >,
) -> ApiResult<Json<SettingsView>> {
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid ChatGPT setup request"))?;
    let _admission = app.0.session.admission.lock().await;
    settings_idle(&app)?;

    #[cfg(not(feature = "oidc"))]
    {
        let _ = (&app, &command.operation_id, &command.model);
        return Err(ApiError(
            StatusCode::NOT_IMPLEMENTED,
            "this build disabled Sign in with ChatGPT",
        ));
    }

    #[cfg(feature = "oidc")]
    {
        let model = command.model.ok_or(ApiError(
            StatusCode::BAD_REQUEST,
            "choose a ChatGPT model before finishing setup",
        ))?;
        let setup = lock(&app.0.chatgpt_setup)
            .clone()
            .filter(|setup| setup.operation_id == command.operation_id)
            .ok_or(ApiError(StatusCode::CONFLICT, "ChatGPT setup is stale"))?;
        if setup.status != "ready" {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "ChatGPT sign-in is not ready for model selection",
            ));
        }
        if !setup.models.iter().any(|entry| entry.slug == model) {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "selected ChatGPT model is not in the authorized catalog",
            ));
        }

        let (idle_timeout, profile, store) = {
            let mut settings = local_settings_guard(&app)?;
            let _path = settings.state_dir.clone().ok_or(ApiError(
                StatusCode::BAD_REQUEST,
                "Sign in with ChatGPT requires durable local state",
            ))?;
            let models = setup
                .models
                .iter()
                .map(|entry| entry.slug.clone())
                .collect::<Vec<_>>();
            let (next, profile) = config::apply_profile_update(
                &settings.file_config,
                config::ProfileUpdate {
                    name: setup.profile_name.clone(),
                    dialect: Some(config::Dialect::EncryptedResponses),
                    kind: config::ProviderKind::OpenaiResponses,
                    base_url: "https://api.openai.com/v1".into(),
                    default_model: Some(model),
                    models,
                    api_key_env: None,
                    api_key_id: None,
                    oauth_connector: Some(setup.connector_id.clone()),
                    oauth_host_id: Some(setup.host_id.clone()),
                    allow_insecure_http: false,
                    token_field: config::TokenField::MaxTokens,
                    include_usage: true,
                    make_default: true,
                },
            )
            .map_err(api_error)?;
            publish_local_file_config(&mut settings, next)?;
            settings.settings.profile_name = setup.profile_name.clone();
            settings.settings.profile = profile.clone();
            (
                settings.settings.idle_timeout,
                profile,
                current_store(&app)?,
            )
        };

        {
            let agent = app.0.session.agent.lock().await;
            crate::register_oauth_profile(
                &agent,
                &setup.profile_name,
                &profile,
                idle_timeout,
                store,
            )
            .map_err(api_error)?;
        }
        refresh_profile_projection(&app)?;
        if let Some(current) = lock(&app.0.chatgpt_setup)
            .as_mut()
            .filter(|current| current.operation_id == command.operation_id)
        {
            current.cancel.cancel();
            current.status = "configured".into();
        }
        let settings = local_settings_guard(&app)?;
        Ok(Json(settings_projection(&settings)))
    }
}

async fn settings_view(Extension(app): Extension<AppState>) -> ApiResult<Json<SettingsView>> {
    let settings = local_settings_guard(&app)?;
    Ok(Json(settings_projection(&settings)))
}

/// Explicit local inspection only. Never return the cache's credential
/// verifier, probe another model, refresh, or change the active selection.
async fn settings_model(
    Extension(app): Extension<AppState>,
    Json(command): Json<SettingsNameCommand>,
) -> ApiResult<Json<crate::catalog::ModelDetail>> {
    let profile = local_settings_guard(&app)?
        .file_config
        .profiles
        .get(&command.name)
        .filter(|p| p.oauth_connector.is_none())
        .cloned()
        .ok_or(ApiError(
            StatusCode::BAD_REQUEST,
            "choose a saved HTTP profile",
        ))?;
    let detail = store_work(move || {
        let id = profile
            .model
            .as_deref()
            .ok_or_else(|| Error::Config("no default model".into()))?;
        crate::catalog::Cache::default_user()?
            .for_connection(&command.name)?
            .detail(&profile, id)
    })
    .await?;
    detail
        .map(Json)
        .ok_or(ApiError(StatusCode::NOT_FOUND, "model unavailable"))
}

struct ConnectionDraft {
    next: config::FileConfig,
    profile: config::Profile,
    key: Option<crate::connection_keys::ApiKey>,
}

fn connection_draft(
    settings: &LocalSettingsState,
    command: SettingsProfileCommand,
    preview: bool,
) -> ApiResult<ConnectionDraft> {
    let name = command.name.clone();
    let existing = settings.file_config.profiles.get(&name);
    if command.create_only && existing.is_some() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "A saved profile already uses that name. Choose another name.",
        ));
    }
    if existing.is_some_and(|profile| profile.oauth_connector.is_some()) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "OAuth-backed ChatGPT profiles must be managed through ChatGPT account controls",
        ));
    }
    let key = command.api_key;
    let stored = existing.and_then(|p| p.api_key_id.as_ref());
    let api_key_id = match (command.auth, key.as_ref(), command.api_key_env.as_deref()) {
        (Some(ConnectionAuth::Keep), None, None)
            if existing.is_some_and(|p| {
                p.base_url == command.base_url && p.kind == command.kind && p.api_key_id.is_some()
            }) =>
        {
            stored.cloned()
        }
        (Some(ConnectionAuth::Key), Some(key), None) => Some(key.id(&name)),
        (Some(ConnectionAuth::Environment), None, Some(env)) if !env.is_empty() => None,
        (Some(ConnectionAuth::None), None, None) => None,
        // Older clients cannot silently drop a stored credential.
        (None, None, _) if stored.is_none() => None,
        _ => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Choose one credential source. Re-enter the key after changing servers.",
            ))
        }
    };
    let (token_field, include_usage) = settings
        .profiles
        .get(&name)
        .filter(|p| p.kind == command.kind && p.base_url == command.base_url)
        .map(|p| (p.token_field, p.include_usage))
        .unwrap_or_else(|| config::Preset::wire_defaults(command.kind, &command.base_url));
    // A draft needs no default model to fetch the list to choose from.
    let mut current;
    let config = if preview {
        current = settings.file_config.clone();
        current.default_profile = None;
        &current
    } else {
        &settings.file_config
    };
    let (next, profile) = config::apply_profile_update(
            config,
            config::ProfileUpdate {
                name: command.name,
                dialect: command.dialect,
                kind: command.kind,
                base_url: command.base_url,
                default_model: command.default_model,
                models: command.models,
                api_key_id,
                api_key_env: command.api_key_env,
                oauth_connector: None,
                oauth_host_id: None,
                allow_insecure_http: command.allow_insecure_http,
                token_field,
                include_usage,
                make_default: !preview && command.make_default,
            },
        )
    .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Check the connection name, endpoint, credential source and model. Saved keys require HTTPS or loopback."))?;
    Ok(ConnectionDraft { next, profile, key })
}

async fn settings_catalog(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<
        Json<SettingsProfileCommand>,
        axum::extract::rejection::JsonRejection,
    >,
) -> ApiResult<Json<Vec<String>>> {
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid connection or API key."))?;
    let ConnectionDraft { profile, key, .. } = {
        let settings = local_settings_guard(&app)?;
        connection_draft(&settings, command, true)?
    };
    let models = if let Some(key) = key {
        key.models(&profile).await
    } else {
        crate::catalog::Cache::default_user()
            .map_err(api_error)?
            .refresh_models(&profile)
            .await
    };
    models.map(Json).map_err(|error| match error {
        Error::Http {
            status: 401 | 403, ..
        } => ApiError(
            StatusCode::BAD_GATEWAY,
            "Provider refused catalog access. Check the credential and its permissions.",
        ),
        Error::Denied(_) => ApiError(
            StatusCode::BAD_REQUEST,
            "Online discovery is unavailable for this connection. Enter a model manually.",
        ),
        _ => ApiError(
            StatusCode::BAD_GATEWAY,
            "Could not load models. Check the endpoint and credential, or enter a model manually.",
        ),
    })
}

async fn settings_profile(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<
        Json<SettingsProfileCommand>,
        axum::extract::rejection::JsonRejection,
    >,
) -> ApiResult<Json<SettingsView>> {
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid settings profile"))?;
    let _admission = app.0.session.admission.lock().await;
    settings_idle(&app)?;
    let name = command.name.clone();
    let (idle_timeout, profile) = {
        let mut settings = local_settings_guard(&app)?;
        let ConnectionDraft { next, profile, key } = connection_draft(&settings, command, false)?;
        publish_connection(&mut settings, next, key.as_ref())?;
        (settings.settings.idle_timeout, profile)
    };
    {
        let agent = app.0.session.agent.lock().await;
        crate::register_local_profile(&agent, &name, &profile, idle_timeout).map_err(api_error)?;
    }
    refresh_profile_projection(&app)?;
    let settings = local_settings_guard(&app)?;
    Ok(Json(settings_projection(&settings)))
}

async fn settings_profile_remove(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<
        Json<SettingsNameCommand>,
        axum::extract::rejection::JsonRejection,
    >,
) -> ApiResult<Json<SettingsView>> {
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid settings request"))?;
    let _admission = app.0.session.admission.lock().await;
    settings_idle(&app)?;

    let (next, oauth_connector) = local_settings_guard(&app)?
        .file_config
        .without_profile(&command.name)
        .map_err(api_error)?;
    #[cfg(feature = "oidc")]
    let mut removal_notice = None;
    #[cfg(not(feature = "oidc"))]
    let removal_notice: Option<String> = None;
    #[cfg(feature = "oidc")]
    if let Some(connector_id) = oauth_connector {
        let (_state_dir, actor) = {
            let settings = local_settings_guard(&app)?;
            (
                settings.state_dir.clone().ok_or(ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "OAuth-backed profile lost its durable state directory",
                ))?,
                crate::sessions::actor(&settings.context, false).map_err(api_error)?,
            )
        };
        let store = current_store(&app)?;
        removal_notice = crate::oidc_flow::disconnect_profile(&store, &actor, &connector_id)
            .await
            .map_err(api_error)?;
    }
    #[cfg(not(feature = "oidc"))]
    if oauth_connector.is_some() {
        return Err(ApiError(
            StatusCode::NOT_IMPLEMENTED,
            "this build cannot disconnect an OAuth-backed ChatGPT profile",
        ));
    }

    {
        let mut settings = local_settings_guard(&app)?;
        publish_local_file_config(&mut settings, next)?;
    }
    app.0
        .session
        .accounts
        .revoke(&command.name)
        .map_err(api_error)?;
    refresh_profile_projection(&app)?;
    let settings = local_settings_guard(&app)?;
    let mut view = settings_projection(&settings);
    view.notice = removal_notice;
    Ok(Json(view))
}

async fn settings_default(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<
        Json<SettingsNameCommand>,
        axum::extract::rejection::JsonRejection,
    >,
) -> ApiResult<Json<SettingsView>> {
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid settings request"))?;
    let _admission = app.0.session.admission.lock().await;
    settings_idle(&app)?;
    {
        let mut settings = local_settings_guard(&app)?;
        let next = settings
            .file_config
            .with_default_profile(&command.name)
            .map_err(api_error)?;
        publish_local_file_config(&mut settings, next)?;
    }
    refresh_profile_projection(&app)?;
    let settings = local_settings_guard(&app)?;
    Ok(Json(settings_projection(&settings)))
}

async fn settings_ui(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<SettingsUiCommand>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Json<SettingsView>> {
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid UI settings"))?;
    let _admission = app.0.session.admission.lock().await;
    settings_idle(&app)?;
    if command.status_lines.is_some() && command.status_line.is_some() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "use status_lines or legacy status_line, not both",
        ));
    }
    let current_ui = local_settings_guard(&app)?.file_config.ui.clone();
    let current_status_lines = current_ui.status_lines.clone();
    let status_lines = command
        .status_lines
        .or_else(|| {
            command.status_line.map(|items| {
                vec![config::StatusLineConfig {
                    region: config::StatusRegion::BelowComposer,
                    items,
                    right_items: Vec::new(),
                }]
            })
        })
        .unwrap_or(current_status_lines);
    let ui = config::UiConfig {
        status_lines,
        tui_mode: command.tui_mode,
        theme: command.theme,
        theme_accent: current_ui.theme_accent.clone(),
        editor_padding_x: command.editor_padding_x,
        output_padding: command.output_padding,
        workspace_editor_padding_x: command
            .workspace_editor_padding_x
            .unwrap_or(current_ui.workspace_editor_padding_x),
        workspace_output_padding: command
            .workspace_output_padding
            .unwrap_or(current_ui.workspace_output_padding),
        terminal_shell: current_ui.terminal_shell,
        terminal: current_ui.terminal,
        autocomplete_max_visible: command.autocomplete_max_visible,
        show_performance: command.show_performance,
        show_ttft: command.show_ttft,
        show_waterfall: command.show_waterfall,
        show_thinking: command.show_thinking,
        show_tool_calls: command.show_tool_calls,
        show_event_notices: current_ui.show_event_notices,
    };
    ui.validate().map_err(api_error)?;
    let mut settings = local_settings_guard(&app)?;
    let mut next = settings.file_config.clone();
    next.ui = ui;
    publish_local_file_config(&mut settings, next)?;
    Ok(Json(settings_projection(&settings)))
}

async fn snapshot(Extension(app): Extension<AppState>) -> ApiResult<Json<Snapshot>> {
    context_flow::visible(&app).await?;
    let persistent = lock(&app.0.session.persistence).clone();
    let hints = if let Some(p) = persistent {
        let session = p.handle.session_id().to_owned();
        store_work(move || p.store.recovery_hints(&p.actor, Some(&session))).await?
    } else {
        Vec::new()
    };
    let mut snapshot = lock(&app.0.session.state).snapshot();
    snapshot.recovery_hints = hints;
    snapshot.accounts = app
        .0
        .session
        .accounts
        .visible_accounts(&app.0.session.actor)
        .unwrap_or_default()
        .into_iter()
        .map(AccountChoice::from)
        .collect();
    Ok(Json(snapshot))
}
async fn accounts(Extension(app): Extension<AppState>) -> ApiResult<Json<Vec<AccountChoice>>> {
    Ok(Json(
        app.0
            .session
            .accounts
            .visible_accounts(&app.0.session.actor)
            .map_err(|_| ApiError(StatusCode::FORBIDDEN, "accounts unavailable"))?
            .into_iter()
            .map(AccountChoice::from)
            .collect(),
    ))
}

fn wire(snapshot: &mut Snapshot, kind: &'static str, data: serde_json::Value) -> WireEvent {
    snapshot.sequence += 1;
    WireEvent {
        sequence: snapshot.sequence,
        kind,
        data,
    }
}
impl Session {
    // Acknowledgement or a view reload must not clear a lost incarnation.
    fn require_worker(&self, agent: &Agent) -> Result<()> {
        if agent.residence_lost() {
            let mut state = lock(&self.state);
            if !state.worker_lost {
                state.worker_lost = true;
                state.snapshot.needs_reconciliation = true;
                state.snapshot.last_error = Some(WORKER_LOST.into());
                if state.running.is_none() {
                    self.changed(&mut state.snapshot);
                }
            }
            return Err(Error::Unavailable(WORKER_LOST));
        }
        Ok(())
    }

    // Inspection can settle a receipt, not restore the retained Runtime.
    fn require_live_input_owner(&self) -> ApiResult<()> {
        if lock(&self.state).worker_lost {
            return Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, WORKER_LOST));
        }
        if let Some(owner) = lock(&self.web_actor).as_ref() {
            owner.require_live_input_owner().map_err(|_| {
                ApiError(StatusCode::CONFLICT, crate::actor_owner::RESTART_REQUIRED)
            })?;
        }
        Ok(())
    }

    fn changed(&self, snapshot: &mut Snapshot) {
        snapshot.revision += 1;
        let revision = snapshot.revision;
        let event = wire(
            snapshot,
            "changed",
            serde_json::json!({"revision":revision}),
        );
        let _ = self.events.send(event);
    }

    fn steerable_turn(&self, run_id: u64, request: &str, turn_id: u64) {
        let mut state = lock(&self.state);
        let Some(pending) = state
            .snapshot
            .pending
            .as_mut()
            .filter(|p| p.run_id == run_id)
        else {
            return;
        };
        pending.steer = Some(SteerTarget {
            request_id: request.to_owned(),
            turn_id,
        });
        let event = wire(
            &mut state.snapshot,
            "changed",
            serde_json::json!({"run_id":run_id}),
        );
        let _ = self.events.send(event);
    }

    fn delta(&self, run_id: u64, text: &str) {
        let mut state = lock(&self.state);
        if let Some(p) = state
            .snapshot
            .pending
            .as_mut()
            .filter(|p| p.run_id == run_id)
        {
            p.answer.push_str(text);
        } else {
            return;
        }
        let event = wire(
            &mut state.snapshot,
            "delta",
            serde_json::json!({"run_id":run_id,"text":text}),
        );
        let _ = self.events.send(event);
    }
    fn tool_event(&self, run_id: u64, record: &ToolRecord) {
        let mut state = lock(&self.state);
        if let Some(p) = state
            .snapshot
            .pending
            .as_mut()
            .filter(|p| p.run_id == run_id)
        {
            if let Some(prior) = p
                .tool_records
                .iter_mut()
                .find(|r| r.call.id == record.call.id)
            {
                *prior = record.clone();
            } else {
                p.tool_records.push(record.clone());
            }
        } else {
            return;
        }
        let event = wire(
            &mut state.snapshot,
            "changed",
            serde_json::json!({"tool_changed":true}),
        );
        let _ = self.events.send(event);
    }
    fn settle(&self, receipt: Option<u64>, result: Result<Turn>, saved: Option<SavedSelection>) {
        let owner = self.require_live_input_owner();
        let mut state = lock(&self.state);
        if state
            .running
            .as_ref()
            .is_none_or(|run| run.web_receipt() != receipt)
        {
            return;
        }
        // Small memory-only receipts retain outcome metadata across reset, not
        // duplicate full transcripts. Durable result lookup comes from SQLite.
        if let Some(run_id) =
            receipt.filter(|id| state.receipts.values().any(|(_, r)| r.run_id == *id))
        {
            let completion = match &result {
                Ok(turn) => {
                    serde_json::json!({"turn_id":turn.id,"outcome":turn.outcome,"error":turn.error.as_deref().map(|e|e.chars().take(2048).collect::<String>()),"needs_reconciliation":turn.needs_reconciliation})
                }
                Err(_) => {
                    serde_json::json!({"outcome":"failed","error":"owner preparation or settlement failed; inspect state","needs_reconciliation":true})
                }
            };
            state.completions.insert(run_id, completion);
        }
        match result {
            Ok(turn) => {
                state.snapshot.needs_reconciliation |= turn.needs_reconciliation;
                state.snapshot.last_error = turn.error.clone();
                state.snapshot.turns.push(turn);
            }
            Err(error) => {
                state.snapshot.last_error = Some(error.to_string());
                if matches!(error, Error::Storage(_))
                    || state
                        .snapshot
                        .pending
                        .as_ref()
                        .is_some_and(|p| !p.tool_records.is_empty())
                {
                    state.snapshot.needs_reconciliation = true;
                }
            }
        }
        if let Err(reason) = owner {
            state.snapshot.needs_reconciliation = true;
            state.snapshot.last_error = Some(reason.1.into());
        }
        if saved.is_some() {
            state.snapshot.saved = saved;
        }
        for (_, r) in state.receipts.values_mut() {
            if Some(r.run_id) == receipt {
                r.state = "settled".into();
            }
        }
        #[cfg(target_os = "linux")]
        side::close(&state.running);
        state.snapshot.pending = None;
        state.running = None;
        self.changed(&mut state.snapshot);
    }
}
// Keep the configured journal on the Session too: acknowledgement reloads it directly.
fn bind_web_retry(
    p: &mut PersistentSession,
    config: Option<&config::FileConfig>,
) -> Result<Option<crate::retry::RetryPolicy>> {
    let Some(config) = config else {
        return Ok(None);
    };
    p.bind_scoped_retries(&config.model_policy).map(Some)
}

async fn ensure_local_persistence(
    app: &AppState,
    selected: &aw_agent_core::ProviderSelection,
    prompt: &str,
    requires_actor: bool,
) -> ApiResult<Option<PersistentSession>> {
    if let Some(existing) = lock(&app.0.session.persistence).clone() {
        return Ok(Some(existing));
    }
    let Some(settings_mutex) = app.0.local_settings.as_ref() else {
        return Ok(None);
    };
    let account = &selected.identity().account_id;
    let model = &selected.identity().model;
    let setup = {
        let settings = settings_mutex
            .lock()
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "settings unavailable"))?;
        let Some(state_dir) = settings.state_dir.clone() else {
            return Ok(None);
        };
        let mut profile = settings.profiles.get(account).cloned().ok_or(ApiError(
            StatusCode::FORBIDDEN,
            "selected profile no longer exists",
        ))?;
        if !profile.effective_models().contains(model) {
            return Err(ApiError(
                StatusCode::FORBIDDEN,
                "selected model is no longer allowed",
            ));
        }
        profile.model = Some(model.to_owned());
        let mut selected = settings.settings.clone();
        selected.profile_name = account.to_owned();
        selected.profile = profile;
        (
            state_dir,
            selected,
            settings.context.clone(),
            settings.tools.clone(),
            settings.title.clone(),
            settings.domain_selector.clone(),
            settings.workspace_selector.clone(),
        )
    };
    let actor = app.0.session.actor.clone();
    let title = setup
        .4
        .unwrap_or_else(|| sessions::prompt_title(prompt).to_owned());
    let store = current_store(app)?;
    let mut agent = app.0.session.agent.lock().await;
    app.0.session.require_worker(&agent).map_err(api_error)?;
    let mut replacement = if !app.0.owned_sessions_only
        && !agent
            .default_selection()
            .is_ok_and(|bound| bound.same_selection(selected))
    {
        match agent.with_initial_personal_selection(selected) {
            Ok(next) => Some(next),
            // Explicit-account hosts can still submit ordinary direct text.
            Err(Error::Denied(_)) if !requires_actor => None,
            Err(error) => return Err(api_error(error)),
        }
    } else {
        None
    };
    let retry_config = app.0.retry_config.clone();
    let created = store_work(move || {
        let binding = sessions::binding(&setup.1, &setup.2, &setup.3)?;
        let mut created = PersistentSession::create_in_workspace(
            store,
            actor,
            binding,
            if title.is_empty() {
                "New agent"
            } else {
                &title
            },
            setup.5.as_deref(),
            setup.6.as_deref(),
            None,
        )?;
        let _ = bind_web_retry(&mut created, retry_config.as_deref())?;
        Ok(created)
    })
    .await?;
    created
        .apply(replacement.as_mut().unwrap_or(&mut *agent))
        .map_err(api_error)?;
    if let Some(next) = replacement {
        *agent = next;
    }
    let saved = saved_selection(&created).map_err(api_error)?;
    *lock(&app.0.session.persistence) = Some(created.clone());
    lock(&app.0.session.state).snapshot.saved = Some(saved);
    Ok(Some(created))
}

fn validate_prompt_id(id: &str) -> ApiResult<()> {
    aw_client::protocol::validate_prompt_id(id)
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid request_id"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PromptReceiptRequest {
    request_id: String,
}

async fn prompt_receipt(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<
        Json<PromptReceiptRequest>,
        axum::extract::rejection::JsonRejection,
    >,
) -> ApiResult<Json<serde_json::Value>> {
    let Json(request) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid receipt lookup"))?;
    read_prompt_receipt(&app, request.request_id)
        .await
        .map(Json)
}

async fn read_prompt_receipt(app: &AppState, request_id: String) -> ApiResult<serde_json::Value> {
    validate_prompt_id(&request_id)?;
    // Let an admission already in progress publish its receipt before observing it.
    let _admission = app.0.session.admission.lock().await;
    let actor = app.0.session.actor.clone();
    let key = format!("{}:{}", actor.as_str(), request_id);
    let durable = if let Some(store) = app.0.session.store.clone() {
        let owned_only = app.0.owned_sessions_only;
        store_work(move || {
            #[cfg(feature = "structured-output")]
            let Some((r, result)) = store.web_receipt_with_result(&actor, &request_id)?
            else {
                return Ok(None);
            };
            #[cfg(not(feature = "structured-output"))]
            let Some(r) = store.web_receipt(&actor, &request_id)?
            else {
                return Ok(None);
            };
            if owned_only && store.session(&actor, &r.session_id)?.owner != actor {
                return Err(Error::Denied(
                    "receipt outside participant's private history",
                ));
            }
            let mut receipt = serde_json::json!({
                "run_id": r.run_id, "revision": r.revision, "state": r.state,
                "session_id": r.session_id, "branch_id": r.branch_id,
            });
            if let Some(digest) = r.output_schema_sha256 {
                receipt["output_schema_sha256"] = digest.into();
            }
            #[cfg(feature = "structured-output")]
            if let Some(result) = result {
                if let Some(answer) = result.structured_answer {
                    receipt["structured_answer"] = serde_json::json!(answer);
                }
                receipt["usage"] = serde_json::json!(result.usage);
            }
            if !r.parts.is_empty() {
                receipt["parts"] = serde_json::json!(r.parts);
            }
            if let Some(id) = r.input_id {
                receipt["input_id"] = id.into();
                if let Some(turn) = r.turn_id {
                    receipt["turn_id"] = turn.into();
                }
            }
            Ok(Some(receipt))
        })
        .await?
    } else {
        None
    };
    let receipt = durable.or_else(|| {
        lock(&app.0.session.state)
            .receipts
            .get(&key)
            .map(|(_, r)| serde_json::json!(r))
    });
    if !auth_alive(app) {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "session expired before receipt disclosure",
        ));
    }
    Ok(serde_json::json!({ "receipt": receipt }))
}

async fn prompt(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<PromptCommand>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<(StatusCode, Json<Receipt>)> {
    let Json(command) = payload.map_err(|error| {
        if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError(error.status(), "prompt exceeds the upload limit")
        } else {
            ApiError(StatusCode::BAD_REQUEST, "invalid prompt request")
        }
    })?;
    submit_prompt(app, command).await
}

async fn submit_prompt(
    app: AppState,
    command: PromptCommand,
) -> ApiResult<(StatusCode, Json<Receipt>)> {
    validate_prompt_id(&command.request_id)?;
    #[cfg(feature = "prompt-media")]
    let has_attachments = !command.attachments.is_empty();
    #[cfg(not(feature = "prompt-media"))]
    let has_attachments = false;
    if (command.prompt.trim().is_empty() && !has_attachments)
        || command.prompt.len() > aw_agent_core::limits::MAX_PROMPT_BYTES
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "prompt outside byte limit",
        ));
    }
    if command.account_id.is_some() != command.model.is_some() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "select both allowed account and model, or neither",
        ));
    }
    // A disconnected HTTP request must not strand an Input between durable admission and drive.
    tokio::spawn(admit_prompt(app, command))
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                "prompt owner failed; inspect original receipt",
            )
        })?
}

async fn admit_prompt(
    app: AppState,
    command: PromptCommand,
) -> ApiResult<(StatusCode, Json<Receipt>)> {
    let _admission = app.0.session.admission.lock().await;
    if !auth_alive(&app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "session expired"));
    }
    let default = lock(&app.0.session.state).snapshot.identity.clone();
    let account = command
        .account_id
        .clone()
        .or_else(|| default.as_ref().map(|value| value.account_id.clone()))
        .ok_or(ApiError(
            StatusCode::FORBIDDEN,
            "configure and select an account/model first",
        ))?;
    let model = command
        .model
        .clone()
        .or_else(|| default.as_ref().map(|value| value.model.clone()))
        .ok_or(ApiError(
            StatusCode::FORBIDDEN,
            "configure and select an account/model first",
        ))?;
    if account.len() > 128 || model.len() > 256 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid account/model label",
        ));
    }
    let fingerprint =
        prompt_input::fingerprint(&command, &account, &model, app.0.session.actor.as_str())?;
    let (command, options, fingerprint) = prompt_input::prepare(command, fingerprint).await?;
    let digest = fingerprint
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let resume = command.resume_revision.is_some();
    let expected_revision = command.resume_revision.unwrap_or(command.expected_revision);
    if resume
        && (!cfg!(target_os = "linux")
            || app.0.owned_sessions_only
            || !options.is_empty()
            || command.retry_operation_id.is_some()
            || command.session_id.is_none()
            || command.branch_id.is_none()
            || lock(&app.0.session.persistence)
                .as_ref()
                .is_none_or(|p| p.allow_transfer))
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "resume requires the original private saved text Input",
        ));
    }
    // The retained owner Store resolves accepted IDs before Session creation,
    // account selection or revision checks, including after an unsaved restart.
    let receipt_key = format!("{}:{}", app.0.session.actor.as_str(), command.request_id);
    let prior = if let Some(store) = app.0.session.store.clone() {
        let actor = app.0.session.actor.clone();
        let request = command.request_id.clone();
        let d = digest.clone();
        let agent = command.canonical_agent.clone();
        store_work(move || prompt_input::lookup(&store, &actor, &request, &d, agent.as_ref()))
            .await?
    } else {
        None
    };
    if let Some(r) = prior {
        if !auth_alive(&app) {
            return Err(ApiError(StatusCode::UNAUTHORIZED, "session expired"));
        }
        if !resume || r.state != "interrupted" || r.native_run_id.is_some() {
            return Ok((StatusCode::ACCEPTED, Json(r.into())));
        }
    } else if resume {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "original prompt receipt unavailable; no submission",
        ));
    }
    if let Some((prior, receipt)) = lock(&app.0.session.state).receipts.get(&receipt_key) {
        if command.canonical_agent.is_none() && prior == &fingerprint {
            return Ok((StatusCode::ACCEPTED, Json(receipt.clone())));
        }
        return Err(ApiError(
            StatusCode::CONFLICT,
            "request ID reused for different input",
        ));
    }
    // Existing receipts stay readable. Even a direct prompt must not bypass a failed Actor.
    app.0.session.require_live_input_owner()?;
    if lock(&app.0.context_job)
        .as_ref()
        .is_some_and(|j| j.result.is_none())
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "summary generation in progress; no prompt queued",
        ));
    }
    let selected = app
        .0
        .session
        .accounts
        .select(&app.0.session.actor, &account, &model)
        .map_err(|_| {
            ApiError(
                StatusCode::FORBIDDEN,
                "selected account/model not permitted; no fallback",
            )
        })?;
    if !options.is_empty() {
        let allowed = {
            let state = lock(&app.0.session.state);
            (!options.has_input_parts() || state.snapshot.prompt_attachments)
                && (options.output_schema().is_none() || state.snapshot.structured_answers)
        };
        if !allowed || command.retry_operation_id.is_some() {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "prompt options require an original private durable Actor submission",
            ));
        }
        selected
            .validate_turn_options(&options)
            .map_err(|error| match error {
                Error::Unavailable(reason) => ApiError(StatusCode::UNPROCESSABLE_ENTITY, reason),
                other => api_error(other),
            })?;
    }
    let originally_unsaved = lock(&app.0.session.persistence).is_none()
        && app
            .0
            .local_settings
            .as_ref()
            .is_some_and(|settings| lock(settings).state_dir.is_some());
    if originally_unsaved {
        // Only the admitted original unsaved target may use the new Session.
        idle_revision(&app, expected_revision)?;
        if lock(&app.0.session.state).snapshot.needs_reconciliation
            || command.session_id.is_some()
            || command.branch_id.is_some()
            || command.retry_operation_id.is_some()
        {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "unsaved target changed; refresh",
            ));
        }
    }
    #[cfg(feature = "surfaces")]
    if command.reviewed_file.is_some() || command.expected_draft_scope.is_some() {
        idle_revision(&app, expected_revision)?;
        workspace::check_prompt_scope(&app, &command, !options.is_empty()).await?;
    }
    let persistence = if command.canonical_agent.is_some() {
        Some(current_persistence(&app)?)
    } else {
        ensure_local_persistence(&app, &selected, &command.prompt, !options.is_empty()).await?
    };
    let created_here = originally_unsaved && persistence.is_some();
    let (next_revision, prompt_agent) = {
        let state = lock(&app.0.session.state);
        if state.running.is_some()
            || state.snapshot.needs_reconciliation
            || state.snapshot.revision != expected_revision
        {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "busy, needs inspection, or stale revision; refresh",
            ));
        }
        if let Some(saved) = &state.snapshot.saved {
            if !created_here
                && (command.session_id.as_deref() != Some(saved.session_id.as_str())
                    || command.branch_id.as_deref() != Some(saved.branch_id.as_str()))
            {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "exact saved session and branch target required",
                ));
            }
        } else if command.session_id.is_some() || command.branch_id.is_some() {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "memory owner has no saved target",
            ));
        }
        if persistence.is_none() && state.receipts.len() >= MAX_RECEIPTS {
            return Err(ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "ephemeral request limit reached",
            ));
        }
        let agent = state.draft_agent.as_ref().unwrap_or(&app.0.session.agent);
        (state.snapshot.revision + 1, agent.clone())
    };
    if !options.is_empty() && persistence.is_none() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "prompt options require a durable Session",
        ));
    }
    // Retries use the journal's original opening, not the retrying client.
    let source = if resume || command.retry_operation_id.is_some() {
        Default::default()
    } else {
        prompt_input::composer_source(&app)
    };
    let (receipt, actor_input, command, source) = if let Some(p) = &persistence {
        let agent = prompt_agent.clone().lock_owned().await;
        app.0.session.require_worker(&agent).map_err(api_error)?;
        let p = p.clone();
        let host = app.0.clone();
        let selected = selected.clone();
        let digest = digest.clone();
        let (reservation, command, source) = store_work(move || {
            let reservation = prompt_input::reserve(
                &host,
                &agent,
                &p,
                &selected,
                (&command, source.clone()),
                &options,
                aw_store::WebInputRequest {
                    request_id: &command.request_id,
                    fingerprint: &digest,
                    view_revision: next_revision,
                },
            )?;
            // The Actor path already checks ownership. A direct append can
            // also target someone else's shared Session.
            let source = if matches!(reservation, prompt_input::Reservation::New(_, None))
                && source.origin() == aw_agent_core::input_history::Origin::Human
                && !p
                    .store
                    .session(&p.actor, p.handle.session_id())
                    .is_ok_and(|s| s.owner == p.actor)
            {
                Default::default()
            } else {
                source
            };
            Ok((reservation, command, source))
        })
        .await?;
        match reservation {
            prompt_input::Reservation::OptionsUnavailable => {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "prompt options require the original private Session and its bound account and model",
                ));
            }
            prompt_input::Reservation::Observed(receipt) => {
                if !auth_alive(&app) {
                    return Err(ApiError(StatusCode::UNAUTHORIZED, "session expired"));
                }
                return Ok((StatusCode::ACCEPTED, Json(receipt.into())));
            }
            prompt_input::Reservation::New(receipt, input) => {
                (receipt.into(), input, command, source)
            }
        }
    } else {
        // A memory receipt can be accepted and cancelled while the Agent is busy.
        (
            Receipt {
                run_id: lock(&app.0.session.state).next_run,
                revision: next_revision,
                state: "accepted".into(),
                parts: Vec::new(),
                output_schema_sha256: None,
            },
            None,
            command,
            source,
        )
    };
    if !auth_alive(&app) {
        if let Some(input) = actor_input {
            store_work(move || input.withdraw_unstarted()).await?;
        }
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "session expired after admission; receipt retained, no replay",
        ));
    }
    let token = CancellationToken::new();
    {
        let mut state = lock(&app.0.session.state);
        state.next_run = state.next_run.max(receipt.run_id.saturating_add(1));
        state.snapshot.revision = next_revision;
        state.snapshot.last_error = None;
        state.snapshot.pending = Some(Pending {
            run_id: receipt.run_id,
            steer: None,
            side_generation: None,
            approval: None,
            prompt: command.prompt.clone(),
            answer: String::new(),
            tool_records: Vec::new(),
            identity: Some(selected.identity().clone()),
        });
        state.running = Some(ForegroundRun::Web {
            receipt: receipt.run_id,
            owner: actor_input.as_ref().map(|input| input.owner.clone()),
            #[cfg(target_os = "linux")]
            followups: Vec::new(),
            #[cfg(target_os = "linux")]
            question: None,
            #[cfg(target_os = "linux")]
            approval: None,
            #[cfg(target_os = "linux")]
            side: None,
            cancel: token.clone(),
        });
        if persistence.is_none() {
            state
                .receipts
                .insert(receipt_key, (fingerprint, receipt.clone()));
        }
        let event = wire(
            &mut state.snapshot,
            "changed",
            serde_json::json!({"revision":next_revision}),
        );
        let _ = app.0.session.events.send(event);
    }
    let session = app.0.session.clone();
    let run_id = receipt.run_id;
    #[cfg(target_os = "linux")]
    let driver_app = app.clone();
    tokio::spawn(async move {
        let mut worker = None;
        let run = async {
            let mut agent = prompt_agent.lock().await;
            session.require_worker(&agent)?;
            if let Some(p) = &persistence {
                if actor_input.is_none() {
                    if agent.session_executor().is_some() {
                        let handle = p.handle.clone();
                        let turn = agent.next_turn_id();
                        let ticket =
                            tokio::task::spawn_blocking(move || handle.worker_turn(turn, None))
                                .await
                                .map_err(|_| Error::Storage("worker Turn preparation failed"))??;
                        worker = Some(ticket);
                    }
                    p.handle.bind_web_receipt(run_id)?;
                }
                if let Some(operation) = &command.retry_operation_id {
                    let op = p.handle.authorize_retry(operation)?;
                    if op.prompt != command.prompt {
                        return Err(Error::Conflict("retry prompt differs from durable original; choose a new operation instead"));
                    }
                    p.handle.bind_retry_operation(operation.clone())?;
                }
            }
            #[cfg(target_os = "linux")]
            let mut side = if actor_input.is_some() && !driver_app.0.owned_sessions_only {
                side::Capture::new(&agent, &selected)
            } else {
                None
            };
            let mut publish = |event: &AgentEvent| {
                match event {
                    AgentEvent::Started { turn_id, .. } if actor_input.is_some() => {
                        #[cfg(target_os = "linux")]
                        if let (Some(capture), Some(p)) = (side.take(), &persistence) {
                            capture.install(&session, run_id, *turn_id, &p.handle);
                        }
                        session.steerable_turn(run_id, &command.request_id, *turn_id);
                    }
                    AgentEvent::Delta { text, .. } => session.delta(run_id, text),
                    AgentEvent::ToolStarted { record, .. }
                    | AgentEvent::ToolFinished { record, .. } => session.tool_event(run_id, record),
                    _ => {}
                }
                Ok(())
            };
            if let Some(input) = &actor_input {
                #[cfg(target_os = "linux")]
                let responder = composer_input::question::Responder::new(
                    &session,
                    &agent,
                    run_id,
                    &command.request_id,
                );
                #[cfg(target_os = "linux")]
                let approval =
                    approval::Responder::new(&driver_app, &agent, run_id, &command.request_id);
                let drive = input
                    .owner
                    .run_web_input(&mut agent, &selected, run_id, token, publish);
                #[cfg(target_os = "linux")]
                let drive = std::pin::pin!(drive);
                #[cfg(target_os = "linux")]
                let drive = composer_input::question::drive(responder, drive);
                #[cfg(target_os = "linux")]
                let drive = approval::drive(approval, drive);
                drive
                    .await?
                    .ok_or(Error::Storage("accepted web Input produced no Turn"))
            } else {
                use std::future::IntoFuture;
                let generate = agent
                    .generate_from(
                        source,
                        aw_agent_core::Generate::text(&command.prompt).using(&selected),
                    )
                    .on_output(&mut publish)
                    .cancel_on(&token)
                    .into_future();
                match &worker {
                    Some(ticket) => ticket.scope(generate).await,
                    None => generate.await,
                }
                .map(aw_agent_core::Turn::into_record)
            }
        };
        // The Actor driver is large. Move only a pinned borrow through the
        // task-local and panic wrappers, then drop the driver before settlement.
        let result = {
            let run = std::pin::pin!(run);
            #[cfg(all(feature = "surfaces", target_os = "linux"))]
            let run = workspace::files::observe(&driver_app, run_id, run);
            std::panic::AssertUnwindSafe(run)
                .catch_unwind()
                .await
                .unwrap_or(Err(Error::Storage(
                    "native execution panicked; restart and inspect durable receipt",
                )))
        };
        // Do not race the original generation's journal writes or replace a
        // committed Turn with a later attachment/receipt error.
        let lost = {
            let agent = prompt_agent.lock().await;
            if agent.needs_reconciliation() {
                lock(&session.state).snapshot.needs_reconciliation = true;
            }
            session.require_worker(&agent).is_err()
        };
        let mut result = result;
        let saved = if let Some(p) = persistence.as_ref().cloned() {
            let direct = actor_input.is_none();
            let recovery = result
                .is_err()
                .then(|| (actor_input.clone(), command.request_id, digest));
            let out = tokio::task::spawn_blocking(move || {
                // Gated Inputs already settled their own ticket inside the Actor driver.
                let settlement = worker
                    .filter(|_| lost)
                    .map(|ticket| ticket.settle_after_loss())
                    .transpose();
                let recovered = recovery.and_then(|(input, request, digest)| {
                    prompt_input::failed_result(input.as_ref(), &p, &request, &digest, run_id, lost)
                        .transpose()
                });
                // Preflight can reject before begin consumes these ephemeral hints.
                let web = !direct || p.handle.clear_web_receipt(run_id).is_ok();
                let retry = p.handle.clear_retry_operation().is_ok();
                let receipt = p.store.settle_web(&p.actor, run_id);
                let saved = if web && retry && receipt.is_ok() && settlement.is_ok() {
                    saved_selection(&p).ok()
                } else {
                    None
                };
                (recovered, saved)
            })
            .await;
            let (recovered, saved) = out.unwrap_or_default();
            if let Some(recovered) = recovered {
                result = recovered;
            }
            if saved.is_none() {
                lock(&session.state).snapshot.needs_reconciliation = true;
                result = result.or(Err(Error::Storage(
                    "receipt settlement failed; restart/recover before continuing",
                )));
            }
            saved
        } else {
            None
        };
        #[cfg(target_os = "linux")]
        if let (Some(input), Some(p)) = (actor_input, persistence) {
            foreground::settle_web(&driver_app, run_id, result, saved, p, input.owner, selected)
                .await;
            return;
        }
        session.settle(Some(run_id), result, saved);
    });
    Ok((StatusCode::ACCEPTED, Json(receipt)))
}
async fn cancel(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<CancelCommand>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid cancellation request"))?;
    let state = lock(&app.0.session.state);
    if command
        .expected_instance
        .as_ref()
        .is_some_and(|original| original != &state.snapshot.instance)
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "original owner instance changed",
        ));
    }
    if let Some(ForegroundRun::Web {
        receipt, cancel, ..
    }) = &state.running
    {
        if *receipt != command.run_id {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "that run is not the active run",
            ));
        }
        cancel.cancel();
        Ok(Json(
            serde_json::json!({"cancellation_requested":true,"run_id":command.run_id}),
        ))
    } else {
        Ok(Json(
            serde_json::json!({"cancellation_requested":false,"run_id":command.run_id,"state":"already_settled"}),
        ))
    }
}
fn current_persistence(app: &AppState) -> ApiResult<PersistentSession> {
    lock(&app.0.session.persistence).clone().ok_or(ApiError(
        StatusCode::CONFLICT,
        "this owner explicitly disabled persistence",
    ))
}
fn current_store(app: &AppState) -> ApiResult<SessionStore> {
    app.0.session.store.clone().ok_or(ApiError(
        StatusCode::FORBIDDEN,
        "this owner has no SQLite State authority",
    ))
}
fn idle_revision(app: &AppState, revision: u64) -> ApiResult<()> {
    if lock(&app.0.context_job)
        .as_ref()
        .is_some_and(|j| j.result.is_none())
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "a summary is still running; inspect or cancel it",
        ));
    }
    let s = lock(&app.0.session.state);
    if s.running.is_some() || s.snapshot.revision != revision {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "session busy or changed; refresh",
        ));
    }
    Ok(())
}
fn has_private_prompt_actor(
    store: Option<&SessionStore>,
    has_owner: bool,
    saved: Option<&SavedSelection>,
) -> bool {
    cfg!(target_os = "linux")
        && has_owner
        && store.is_some_and(|s| s.directory().is_some())
        && saved.is_none_or(|s| !s.imported)
}

fn update_projection(
    app: &AppState,
    agent: &Agent,
    saved: Option<SavedSelection>,
    preserve_gate: bool,
) -> Snapshot {
    let private_actor = has_private_prompt_actor(
        app.0.session.store.as_ref(),
        !app.0.owned_sessions_only
            && (app.0.local_settings.is_some() || lock(&app.0.session.web_actor).is_some()),
        saved.as_ref(),
    );
    let restart = app.0.session.require_live_input_owner().err();
    let mut state = lock(&app.0.session.state);
    let prior = state.snapshot.needs_reconciliation;
    state.snapshot.prompt_attachments = private_actor && cfg!(feature = "prompt-media");
    state.snapshot.structured_answers = private_actor && cfg!(feature = "structured-output");
    state.snapshot.followup_queue = private_actor;
    #[cfg(all(feature = "surfaces", target_os = "linux"))]
    {
        state.files = Default::default();
    }
    state.draft_agent = None;
    state.snapshot.turns = agent.turns().to_vec();
    state.snapshot.saved = saved;
    state.snapshot.context_checkpoint = agent.history_state().summary.is_some();
    state.snapshot.context_blocks = agent.history_state().context_blocks;
    // The browser gates Send, Run and Resume on this projection, including after acknowledgement.
    state.snapshot.needs_reconciliation =
        restart.is_some() || agent.needs_reconciliation() || (preserve_gate && prior);
    state.snapshot.pending = None;
    state.snapshot.last_error = restart.map(|reason| reason.1.into());
    state.snapshot.revision += 1;
    let revision = state.snapshot.revision;
    let event = wire(
        &mut state.snapshot,
        "changed",
        serde_json::json!({"revision":revision}),
    );
    let _ = app.0.session.events.send(event);
    state.snapshot()
}
enum ViewChange {
    New,
    Open(String, String),
    #[cfg(target_os = "linux")]
    OpenAgent(aw_control::AgentRef),
    Fork(String, Option<String>),
    Checkpoint(String),
}
async fn change_view(
    app: &AppState,
    revision: u64,
    change: ViewChange,
) -> ApiResult<Json<Snapshot>> {
    change_view_with_membership(app, revision, change, false).await
}

async fn change_view_with_membership(
    app: &AppState,
    revision: u64,
    change: ViewChange,
    allow_explicit_member: bool,
) -> ApiResult<Json<Snapshot>> {
    let _admission = app.0.session.admission.lock().await;
    if !auth_alive(app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "session expired"));
    }
    idle_revision(app, revision)?;
    // Rebinding would drop the poisoned owner and allow a fresh attachment without a restart.
    app.0.session.require_live_input_owner()?;
    let mut agent = app
        .0
        .session
        .agent
        .try_lock()
        .map_err(|_| ApiError(StatusCode::CONFLICT, "run still settling"))?;
    app.0.session.require_worker(&agent).map_err(api_error)?;
    let p = lock(&app.0.session.persistence).clone();
    let store = current_store(app)?;
    let actor = app.0.session.actor.clone();
    let setup = if p.is_none() {
        match &change {
            ViewChange::Open(..) => {}
            #[cfg(target_os = "linux")]
            ViewChange::OpenAgent(_) => {}
            _ => return Err(ApiError(StatusCode::CONFLICT, "no saved Session selected")),
        }
        let settings = local_settings_guard(app)?;
        Some((
            settings.settings.clone(),
            settings.context.clone(),
            settings.tools.clone(),
        ))
    } else {
        None
    };
    let owned = app.0.owned_sessions_only;
    // Serialize changes to the execution binding with original-owner socket calls.
    #[cfg(target_os = "linux")]
    let local_control = app.0.local_control.clone().write_owned().await;
    let retry_config = app.0.retry_config.clone();
    let (next, view, saved, pre_dispatch) = store_work(move || {
        if let ViewChange::Open(ref session, _) = change {
            if owned && !allow_explicit_member && store.session(&actor, session)?.owner != actor {
                return Err(Error::Denied(
                    "this participant can open only its own private history",
                ));
            }
        }
        let configured_binding = || {
            let (settings, context, tools) =
                setup.ok_or(Error::Denied("local Session binding unavailable"))?;
            sessions::binding(&settings, &context, &tools)
        };
        let inherited = p
            .as_ref()
            .map(|p| (p.handle.retry_policy().clone(), p.handle.retry_ceilings()));
        let mut next = match (p, change) {
            (Some(p), ViewChange::New) => p.new_session("New owner conversation")?,
            (Some(p), ViewChange::Open(s, b)) => {
                if allow_explicit_member {
                    p.open_session_with_context_transfer(&s, &b)?
                } else {
                    p.open_session(&s, &b)?
                }
            }
            #[cfg(target_os = "linux")]
            (p, ViewChange::OpenAgent(reference)) => {
                let (_, startup) = store.select_local_agent(&actor, reference.as_str(), None)?;
                let binding = match p {
                    Some(current) => current.binding,
                    None => configured_binding()?,
                };
                PersistentSession::open_local_agent(store, actor, binding, &startup)?
            }
            (Some(p), ViewChange::Fork(n, at)) => p.fork(&n, at.as_deref())?,
            (Some(p), ViewChange::Checkpoint(s)) => p.checkpoint(&s)?,
            (None, ViewChange::Open(s, b)) => {
                PersistentSession::open(store, actor, configured_binding()?, &s, &b, false)?
            }
            _ => return Err(Error::Denied("no saved Session selected")),
        };
        let view = next.view()?;
        let mut pre_dispatch = None;
        if retry_config.is_none() {
            // An SDK host can supply a resolved policy without Settings.
            if let Some((policy, limits)) = inherited {
                next.handle = next
                    .handle
                    .with_retry_policy(policy)?
                    .with_retry_ceilings(limits)?;
            }
        } else if !allow_explicit_member || view.session.owner == next.actor {
            pre_dispatch = bind_web_retry(&mut next, retry_config.as_deref())?;
        }
        let saved = saved_selection(&next)?;
        Ok((next, view, saved, pre_dispatch))
    })
    .await?;
    let shared_read_only = allow_explicit_member && view.session.owner != next.actor;
    let draft_agent = if shared_read_only {
        // Keep the private binding parked. Only the sealed draft receipt can
        // authorize a submission through this participant's shared projection.
        let mut draft = agent.fresh_execution_identity().map_err(api_error)?;
        draft
            .load_history(view.history.clone(), Some(Arc::new(next.handle.clone())))
            .map_err(api_error)?;
        Some(Arc::new(tokio::sync::Mutex::new(draft)))
    } else {
        None
    };
    #[cfg(target_os = "linux")]
    let mut retirement = None;
    if !shared_read_only {
        let previous_binding = agent.execution_binding().cloned();
        let applied = next.apply(&mut agent);
        // Even a failed load can replace the Agent. Retire the exact original binding.
        if previous_binding.as_ref() != agent.execution_binding() {
            *lock(&app.0.session.web_actor) = None;
            #[cfg(target_os = "linux")]
            if local_control.is_some() {
                app.0.local_control_retired.cancel();
                retirement = Some(retire_local_control(local_control));
            }
        }
        applied.map_err(api_error)?;
        // Team uses the selected participant's scope. Other launchers own
        // their in-Turn settings (including explicit CLI overrides).
        if let Some(policy) = pre_dispatch.filter(|_| owned) {
            agent.set_pre_dispatch_policy(policy).map_err(api_error)?;
        }
    }
    *lock(&app.0.session.persistence) = Some(next);
    let snapshot = if let Some(draft) = draft_agent {
        let history = view.history;
        let mut state = lock(&app.0.session.state);
        state.draft_agent = Some(draft);
        let prior = state.snapshot.needs_reconciliation;
        #[cfg(all(feature = "surfaces", target_os = "linux"))]
        {
            state.files = Default::default();
        }
        state.snapshot.turns = history.turns;
        state.snapshot.prompt_attachments = false;
        state.snapshot.structured_answers = false;
        state.snapshot.followup_queue = false;
        state.snapshot.saved = Some(saved);
        state.snapshot.context_checkpoint = history.summary.is_some();
        state.snapshot.context_blocks = history.context_blocks;
        state.snapshot.needs_reconciliation = history.needs_reconciliation || prior;
        state.snapshot.pending = None;
        state.snapshot.last_error = None;
        state.snapshot.revision += 1;
        let revision = state.snapshot.revision;
        let event = wire(
            &mut state.snapshot,
            "changed",
            serde_json::json!({"revision":revision}),
        );
        let _ = app.0.session.events.send(event);
        state.snapshot()
    } else {
        update_projection(app, &agent, Some(saved), false)
    };
    #[cfg(target_os = "linux")]
    if let Some(retire) = retirement {
        retire.await.map_err(api_error)?;
    }
    if !auth_alive(app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "session expired"));
    }
    Ok(Json(snapshot))
}
async fn reset(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<ResetCommand>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid reset request"))?;
    let durable = lock(&app.0.session.persistence).is_some();
    if durable {
        return change_view(&app, command.expected_revision, ViewChange::New).await;
    }
    let _admission = app.0.session.admission.lock().await;
    if !auth_alive(&app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "session expired"));
    }
    idle_revision(&app, command.expected_revision)?;
    let mut agent = app
        .0
        .session
        .agent
        .try_lock()
        .map_err(|_| ApiError(StatusCode::CONFLICT, "run still active"))?;
    app.0.session.require_worker(&agent).map_err(api_error)?;
    agent.reset().map_err(api_error)?;
    Ok(Json(update_projection(&app, &agent, None, true)))
}
async fn acknowledge(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<AcknowledgeCommand>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid acknowledgement"))?;
    let _admission = app.0.session.admission.lock().await;
    if !auth_alive(&app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "session expired"));
    }
    idle_revision(&app, command.expected_revision)?;
    if lock(&app.0.session.state).draft_agent.is_some() {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "shared view cannot acknowledge private effects",
        ));
    }
    if !command.confirmed_inspected {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "explicit inspection confirmation required",
        ));
    }
    let mut agent = app
        .0
        .session
        .agent
        .try_lock()
        .map_err(|_| ApiError(StatusCode::CONFLICT, "run still active"))?;
    match (
        &command.expected_instance,
        &command.session_id,
        &command.branch_id,
    ) {
        (None, None, None) => {}
        (Some(instance), Some(session), Some(branch)) => {
            let state = lock(&app.0.session.state);
            if &state.snapshot.instance != instance
                || state
                    .snapshot
                    .saved
                    .as_ref()
                    .is_none_or(|saved| &saved.session_id != session || &saved.branch_id != branch)
                || agent.execution_binding().is_none_or(|bound| {
                    bound.session_id() != session || bound.branch_id() != branch
                })
            {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "original inspected Session or owner changed",
                ));
            }
        }
        _ => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "inspection requires the complete owner, Session and branch target",
            ))
        }
    }
    app.0.session.require_worker(&agent).map_err(api_error)?;
    agent.acknowledge_reconciliation(match app.1 {
        Authority::Browser | Authority::Trusted(_) => "Paired browser explicitly confirms inspection of interrupted effects/imported history",
        Authority::Local(_) => "Authenticated same-UID native client explicitly confirms inspection of interrupted effects/imported history",
        Authority::LocalWeb => "Local single-user browser explicitly confirms inspection of interrupted effects/imported history",
    }).await.map_err(api_error)?;
    let persistent = lock(&app.0.session.persistence).clone();
    let saved = if let Some(p) = persistent {
        let (view, saved) = store_work(move || Ok((p.view()?, saved_selection(&p)?))).await?;
        // Retain the existing journal handle; only refresh the global hazard bit.
        let handle = current_persistence(&app)?.handle;
        agent
            .load_history(view.history, Some(Arc::new(handle)))
            .map_err(api_error)?;
        Some(saved)
    } else {
        None
    };
    Ok(Json(update_projection(&app, &agent, saved, false)))
}
async fn session_list(Extension(app): Extension<AppState>) -> ApiResult<Response> {
    agent_view::catalog(&app).await
}
async fn branch_list(Extension(app): Extension<AppState>) -> ApiResult<Json<serde_json::Value>> {
    let p = current_persistence(&app)?;
    let branches = store_work(move || p.branches()).await?;
    Ok(Json(serde_json::json!({"branches":branches})))
}
async fn tree_view(Extension(app): Extension<AppState>) -> ApiResult<Json<serde_json::Value>> {
    let p = current_persistence(&app)?;
    let view=store_work(move||Ok(serde_json::json!({"nodes":p.store.tree(&p.actor,p.handle.session_id())?,"branches":p.branches()?}))).await?;
    Ok(Json(view))
}
async fn stored_usage(
    Extension(app): Extension<AppState>,
) -> ApiResult<Json<aw_store::StoredUsage>> {
    let p = current_persistence(&app)?;
    Ok(Json(
        store_work(move || p.store.usage(&p.actor, p.handle.session_id())).await?,
    ))
}
async fn export_view(Extension(app): Extension<AppState>) -> ApiResult<Response> {
    let p = current_persistence(&app)?;
    let bytes = store_work(move || p.store.export_jsonl(&p.actor, p.handle.session_id())).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=aw-session.jsonl",
            ),
        ],
        bytes,
    )
        .into_response())
}
async fn open_session(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<OpenCommand>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let Json(c) = payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid open request"))?;
    change_view(
        &app,
        c.expected_revision,
        ViewChange::Open(c.session_id, c.branch),
    )
    .await
}
async fn fork_session(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<ForkCommand>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let Json(c) = payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid fork request"))?;
    change_view(
        &app,
        c.expected_revision,
        ViewChange::Fork(c.name, c.at_node),
    )
    .await
}
async fn checkpoint(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<CheckpointCommand>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Json<Snapshot>> {
    let Json(c) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid checkpoint request"))?;
    change_view(&app, c.expected_revision, ViewChange::Checkpoint(c.summary)).await
}
async fn logout(
    Extension(app): Extension<AppState>,
    Extension(site): Extension<Arc<BrowserOrigin>>,
) -> ApiResult<Response> {
    if matches!(app.1, Authority::LocalWeb) {
        return Ok(Json(serde_json::json!({
            "locked": false,
            "local_single_user": true
        }))
        .into_response());
    }
    let last = {
        let mut auth = lock(&app.0.auth);
        if app.0.trust.is_some() {
            devices::logout(&app, &mut auth)?
        } else {
            auth.cookie_hash = None;
            auth.sibling_cookie_hashes.clear();
            auth.invite = None;
            true
        }
    };
    let shared_owner = app.0.local_owner_uid.is_some() && app.0.trust.is_none();
    if last {
        shutdown_browser_resources(&app).await;
        let _ = app.0.session.events.send(WireEvent {
            sequence: 0,
            kind: "auth_expired",
            data: serde_json::json!({}),
        });
        if !shared_owner {
            if let Some(token) = &lock(&app.0.session.state).running {
                token.cancel();
            }
        }
    }
    let mut response = Json(serde_json::json!({
        "locked": true, "restart_owner_to_pair": last, "local_owner_continues": shared_owner || !last
    })).into_response();
    response
        .headers_mut()
        .insert(header::SET_COOKIE, session_cookie(&app, &site, "", 0)?);
    Ok(response)
}
struct EventStream {
    app: AppState,
    receiver: broadcast::Receiver<WireEvent>,
    first: Option<Snapshot>,
    last: u64,
    _permit: OwnedSemaphorePermit,
    terminated: bool,
}
async fn events(
    Extension(app): Extension<AppState>,
) -> ApiResult<Sse<impl futures_util::Stream<Item = std::result::Result<Event, Infallible>>>> {
    context_flow::visible(&app).await?;
    let permit = app
        .0
        .event_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError(StatusCode::TOO_MANY_REQUESTS, "too many event views"))?;
    // Subscribe before taking the snapshot; then discard events at/below its
    // high-water mark. A lagged client gets an explicit fresh snapshot.
    let receiver = app.0.session.events.subscribe();
    let first = lock(&app.0.session.state).snapshot();
    let state = EventStream {
        app,
        receiver,
        last: first.sequence,
        first: Some(first),
        _permit: permit,
        terminated: false,
    };
    let stream = stream::unfold(state, |mut s| async move {
        if s.terminated {
            return None;
        }
        loop {
            if s.app.0.shutdown.is_cancelled() {
                return None;
            }
            if !auth_alive(&s.app) {
                s.terminated = true;
                return Some((Ok(Event::default().event("auth_expired").data("{}")), s));
            }
            if context_flow::visible(&s.app).await.is_err() {
                s.terminated = true;
                return Some((Ok(Event::default().event("context_revoked").data("{}")), s));
            }
            if let Some(first) = s.first.take() {
                let event = Event::default()
                    .event("snapshot")
                    .id(first.sequence.to_string())
                    .data(serde_json::to_string(&first).unwrap_or_else(|_| "{}".into()));
                return Some((Ok(event), s));
            }
            let next = tokio::select! {
                biased;
                _=s.app.0.shutdown.cancelled()=>return None,
                value=s.receiver.recv()=>Some(value),
                _=tokio::time::sleep(Duration::from_secs(15))=>None,
            };
            if !auth_alive(&s.app) {
                s.terminated = true;
                return Some((Ok(Event::default().event("auth_expired").data("{}")), s));
            }
            match next {
                None => return Some((Ok(Event::default().comment("keepalive")), s)),
                Some(Ok(event)) if event.kind == "devices_changed" => {
                    return Some((Ok(Event::default().event("devices_changed").data("{}")), s));
                }
                Some(Ok(event)) => {
                    if context_flow::visible(&s.app).await.is_err() {
                        s.terminated = true;
                        return Some((Ok(Event::default().event("context_revoked").data("{}")), s));
                    }
                    if event.kind == "auth_expired" {
                        s.terminated = true;
                        return Some((Ok(Event::default().event("auth_expired").data("{}")), s));
                    }
                    if event.sequence <= s.last {
                        continue;
                    }
                    s.last = event.sequence;
                    return Some((
                        Ok(Event::default()
                            .event(event.kind)
                            .id(event.sequence.to_string())
                            .data(event.data.to_string())),
                        s,
                    ));
                }
                Some(Err(broadcast::error::RecvError::Lagged(_))) => {
                    let snapshot = lock(&s.app.0.session.state).snapshot();
                    s.last = snapshot.sequence;
                    s.first = Some(snapshot);
                }
                Some(Err(broadcast::error::RecvError::Closed)) => return None,
            }
        }
    });
    Ok(Sse::new(stream))
}

#[cfg(test)]
mod tests {
    use super::*;
    mod agent_views {
        use super::*;
        include!("web/agent_view_tests.rs");
    }
    mod browser_pairing {
        use super::*;
        include!("web/browser_invite_tests.rs");
    }
    #[cfg(feature = "surfaces")]
    mod docking {
        use super::*;
        include!("web/dock/tests.rs");
        include!("web/dock/review_tests.rs");
        include!("web/dock/lifecycle_tests.rs");
    }
    #[cfg(feature = "surfaces")]
    mod delegated_surfaces {
        use super::*;
        include!("web/delegated_surface_tests.rs");
    }
    #[cfg(feature = "oidc")]
    mod publication_http_measure {
        use super::*;
        include!("web/publication_http_measure.rs");
    }
    use aw_agent_core::{
        AgentOptions, ModelCall, ModelFuture, ModelIntent, ModelOutput, ModelReply, Provider,
        RequestSupport,
    };
    use axum::body::{to_bytes, Body};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tower::ServiceExt;
    const CODE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const HOST: &str = "127.0.0.1:8787";
    #[test]
    fn resource_summary_serializes_only_safe_labels() {
        let value = serde_json::to_value(ResourceSummary {
            context: vec!["system prompt · config · 10 B".into()],
            skills: vec!["review · /local/review.md · 20 B".into()],
        })
        .unwrap();
        assert_eq!(value["context"][0], "system prompt · config · 10 B");
        assert_eq!(value["skills"][0], "review · /local/review.md · 20 B");
        assert!(value.get("text").is_none());
    }

    #[cfg(feature = "surfaces")]
    #[derive(Debug)]
    struct FixtureRemoteRouter {
        targets: Vec<RemoteWorkspaceTargetDescriptor>,
    }
    #[cfg(feature = "surfaces")]
    impl RemoteWorkspaceTargetRouter for FixtureRemoteRouter {
        fn descriptors(&self) -> Vec<RemoteWorkspaceTargetDescriptor> {
            self.targets.clone()
        }

        fn capabilities(
            &self,
            target_id: &str,
        ) -> std::result::Result<serde_json::Value, RemoteWorkspaceTargetError> {
            if self.targets.iter().any(|target| target.id == target_id) {
                Ok(serde_json::json!({
                    "schema":1,
                    "root":"remote",
                    "source_id":"surface_remote_fixture",
                    "view_root":{"id":"scope_remote_fixture","label":"remote"},
                    "files":true,
                    "git_read":true,
                    "git_write":false,
                    "terminals":false,
                    "sites":[],
                    "max_terminals":0,
                    "terminal_lease_seconds":0
                }))
            } else {
                Err(RemoteWorkspaceTargetError {
                    code: RemoteWorkspaceTargetErrorCode::Denied,
                    message: "remote Workspace target unavailable",
                    source_id: None,
                    scope_id: None,
                })
            }
        }

        fn execute(
            &self,
            target_id: &str,
            command: aw_surfaces::Command,
        ) -> std::result::Result<serde_json::Value, RemoteWorkspaceTargetError> {
            if !self.targets.iter().any(|target| target.id == target_id) {
                return Err(RemoteWorkspaceTargetError {
                    code: RemoteWorkspaceTargetErrorCode::Denied,
                    message: "remote Workspace target unavailable",
                    source_id: None,
                    scope_id: None,
                });
            }
            match command {
                aw_surfaces::Command::View {
                    source_id,
                    scope_id,
                    request,
                } => Ok(serde_json::json!({
                    "source_id":source_id,
                    "scope_id":scope_id,
                    "result":{"kind":"fixture","request":request}
                })),
                _ => Err(RemoteWorkspaceTargetError {
                    code: RemoteWorkspaceTargetErrorCode::Denied,
                    message: "remote Workspace target accepts read-only View commands only",
                    source_id: None,
                    scope_id: None,
                }),
            }
        }
    }

    struct Echo(Arc<AtomicUsize>);
    impl Provider for Echo {
        fn invoke<'a>(&'a self, _: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async move {
                self.0.fetch_add(1, Ordering::SeqCst);
                out.text("hi <script> nope")?;
                Ok(ModelReply::answer(Default::default()))
            })
        }
    }
    fn app() -> (Router, AppState, Arc<AtomicUsize>) {
        app_with_browser_origin(None)
    }

    fn app_with_browser_origin(
        configured_origin: Option<&str>,
    ) -> (Router, AppState, Arc<AtomicUsize>) {
        let address = HOST.parse().unwrap();
        paired_app_at(
            address,
            configured_origin
                .map(|value| resolve_browser_origin(address, Some(value.into())).unwrap()),
        )
    }

    fn paired_app_at(
        address: SocketAddr,
        browser: Option<BrowserOrigins>,
    ) -> (Router, AppState, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let agent = Agent::builder()
            .model(
                Arc::new(Echo(calls.clone())),
                AgentOptions::new("fixture", "test-model"),
            )
            .build()
            .unwrap();
        let (r, s) =
            application_with_workspace_origin(agent, None, None, address, CODE, browser).unwrap();
        (r, s, calls)
    }
    fn local_app() -> (Router, AppState, PathBuf) {
        local_app_at(HOST.parse().unwrap(), Vec::new())
    }

    fn local_app_at(
        address: SocketAddr,
        #[cfg(feature = "surfaces")] remote_workspace_targets: Vec<RemoteWorkspaceTargetDescriptor>,
        #[cfg(not(feature = "surfaces"))] remote_workspace_targets: Vec<()>,
    ) -> (Router, AppState, PathBuf) {
        let root =
            std::env::temp_dir().join(format!("aw-local-web-test-{}", random_token().unwrap()));
        std::fs::create_dir_all(&root).unwrap();
        let (agent, local) = local_fixture(root.clone(), remote_workspace_targets);
        let uid = local.context.effective_uid;
        let (router, state) = application_scoped(
            agent,
            None,
            ApplicationScope {
                workspace_options: None,
                browser: resolve_browser_origin(address, None).unwrap(),
                pairing_code: CODE.to_owned(),
                local_owner_uid: uid,
                owned_sessions_only: false,
                authority: Authority::LocalWeb,
                local_settings: Some(local),
            },
        )
        .unwrap();
        (router, state, root)
    }

    fn local_fixture(
        root: PathBuf,
        #[cfg(feature = "surfaces")] remote_workspace_targets: Vec<RemoteWorkspaceTargetDescriptor>,
        #[cfg(not(feature = "surfaces"))] remote_workspace_targets: Vec<()>,
    ) -> (Agent, LocalWebOptions) {
        let context = ExecutionContext::capture(&root).unwrap();
        let profile = config::builtins().remove("ollama").unwrap();
        let settings = config::Settings {
            profile_name: "ollama".into(),
            profile,
            system_prompt: "test system".into(),
            request_timeout: Duration::from_secs(10),
            idle_timeout: Duration::from_secs(10),
            max_output_bytes: config::MAX_OUTPUT_BYTES,
        };
        let tools = LocalToolOptions {
            root: root.clone(),
            mode: crate::ToolMode::Off,
            selected_tools: Vec::new(),
            require_write_approval: false,
            require_bash_approval: false,
            execution_site: "local".into(),
            bash: None,
            process_input: false,
            local_process_containment: Default::default(),
            agent_jobs: Default::default(),
            events: Default::default(),
            operation_router: Default::default(),
            graph_policy_router: Default::default(),
            graph_host_tools: Default::default(),
            allow_agent_graph: false,
            allow_wake: false,
            durable_jobs: false,
            private_state_dir: None,
            concurrency: crate::LocalToolConcurrency::default(),
            limits: crate::LocalToolLimits::default(),
        };
        let agent = crate::unconfigured_execution(&settings, &context, &tools).unwrap();
        let local = LocalWebOptions {
            config_path: Some(root.join("config.toml")),
            file_config: config::FileConfig::default(),
            profiles: config::builtins(),
            settings,
            context,
            tools,
            state_dir: None,
            store: None,
            title: None,
            domain_selector: None,
            workspace_selector: None,
            resources: ResourceSummary::default(),
            #[cfg(feature = "surfaces")]
            remote_workspace_router: if remote_workspace_targets.is_empty() {
                None
            } else {
                Some(Arc::new(FixtureRemoteRouter {
                    targets: remote_workspace_targets.clone(),
                }))
            },
        };
        #[cfg(not(feature = "surfaces"))]
        let _ = remote_workspace_targets;
        (agent, local)
    }

    #[cfg(unix)]
    #[test]
    fn embedded_web_binds_chat_budgets_before_first_session() -> Result<()> {
        let root = crate::test_support::temp_dir("web-budget");
        let store = SessionStore::open(&root)?;
        let start = |attempts| {
            let (agent, mut local) = local_fixture(root.clone(), Vec::new());
            local.state_dir = Some(root.clone());
            local.store = Some(store.clone());
            local.file_config = config::parse(
                &format!("[[chat_budget]]\nscope='store'\nattempts={attempts}"),
                None,
            )?;
            trusted::application(agent, None, None, local, HOST.parse().unwrap(), None, false)
        };
        drop(start(0)?);
        drop(start(0)?);
        assert!(matches!(start(1), Err(Error::Conflict(_))));
        drop(store);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn trusted_browser_requires_consent_and_survives_only_until_revocation() {
        let root = std::env::temp_dir().join(random_token().unwrap());
        let address = HOST.parse().unwrap();
        let origin = format!("https://{HOST}");
        let start = |site| {
            let store = SessionStore::open(&root).unwrap();
            let (agent, mut local) = local_fixture(root.clone(), Vec::new());
            local.state_dir = Some(root.clone());
            local.store = Some(store);
            trusted::application(agent, None, None, local, address, site, false)
        };
        let settings = |cookie| {
            request_at_origin(
                "GET",
                "/api/settings",
                serde_json::Value::Null,
                cookie,
                &origin,
            )
        };
        let (router, app, code) = start(None).unwrap();
        let pair = |consent| {
            request_at_origin(
                "POST",
                "/api/pair",
                serde_json::json!({"code":code,"trust":consent}),
                None,
                &origin,
            )
        };
        assert_eq!(
            router
                .clone()
                .oneshot(settings(None))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            router.clone().oneshot(pair(false)).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
        let response = router.clone().oneshot(pair(true)).await.unwrap();
        let header = response.headers()[header::SET_COOKIE].to_str().unwrap();
        assert!(
            header.starts_with("__Host-")
                && header.contains("; Secure")
                && header.contains("; HttpOnly")
        );
        let cookie = Some(header.split(';').next().unwrap());
        assert_eq!(
            router.oneshot(pair(true)).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        drop(app);

        assert!(matches!(
            start(Some("https://localhost:8787")),
            Err(Error::Denied(_))
        ));
        let (router, app, _) = start(None).unwrap();
        assert_eq!(
            router
                .clone()
                .oneshot(settings(cookie))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        let post =
            |path: &str| request_at_origin("POST", path, serde_json::json!({}), cookie, &origin);
        assert_eq!(
            router
                .clone()
                .oneshot(post("/api/browser/invite"))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let issue = request_at_origin(
            "POST",
            "/api/browser/invite",
            serde_json::json!({"trust":true}),
            cookie,
            &origin,
        );
        let invitation = router.clone().oneshot(issue).await.unwrap();
        let body = to_bytes(invitation.into_body(), 8192).await.unwrap();
        let invitation: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let redeem = || {
            request_at_origin(
                "POST",
                "/api/pair",
                serde_json::json!({
                    "code":invitation["code"], "trust":true, "name":"Tablet"
                }),
                None,
                &origin,
            )
        };
        let second = router.clone().oneshot(redeem()).await.unwrap();
        let second = second.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        assert_eq!(
            router.clone().oneshot(redeem()).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        // The second profile sees the same roster from its own perspective.
        let path = "/api/browser/devices";
        let list = request_at_origin("GET", path, serde_json::Value::Null, Some(&second), &origin);
        let response = router.clone().oneshot(list).await.unwrap();
        let body = to_bytes(response.into_body(), 8192).await.unwrap();
        let roster: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let devices = roster["devices"].as_array().unwrap();
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0]["current"], false);
        assert_eq!(devices[1]["name"], "Tablet");
        assert_eq!(devices[1]["current"], true);
        assert!(devices
            .iter()
            .all(|device| device.get("cookie_hash").is_none()));
        let revoke = request_at_origin(
            "POST",
            path,
            serde_json::json!({"action":"revoke", "id":devices[0]["id"]}),
            Some(&second),
            &origin,
        );
        assert_eq!(
            router.oneshot(revoke).await.unwrap().status(),
            StatusCode::OK
        );
        drop(app);
        let (router, app, _) = start(None).unwrap();
        assert_eq!(
            router
                .clone()
                .oneshot(settings(cookie))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            router
                .clone()
                .oneshot(settings(Some(&second)))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        let logout = request_at_origin(
            "POST",
            "/api/logout",
            serde_json::json!({}),
            Some(&second),
            &origin,
        );
        assert_eq!(
            router.oneshot(logout).await.unwrap().status(),
            StatusCode::OK
        );
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
    }

    fn request(method: &str, path: &str, body: serde_json::Value, cookie: Option<&str>) -> Request {
        request_at_origin(method, path, body, cookie, &format!("http://{HOST}"))
    }

    fn request_at_origin(
        method: &str,
        path: &str,
        body: serde_json::Value,
        cookie: Option<&str>,
        origin: &str,
    ) -> Request {
        let authority = origin
            .strip_prefix("http://")
            .or_else(|| origin.strip_prefix("https://"))
            .expect("expected browser origin");
        let mut b = Request::builder()
            .method(method)
            .uri(path)
            .header("host", authority)
            .header("origin", origin)
            .header("content-type", "application/json");
        if let Some(cookie) = cookie {
            b = b.header("cookie", cookie);
        }
        b.body(Body::from(body.to_string())).unwrap()
    }
    async fn paired(r: &Router) -> String {
        let response = r
            .clone()
            .oneshot(request(
                "POST",
                "/api/pair",
                serde_json::json!({"code":CODE}),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .to_owned();
        assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
        cookie.split(';').next().unwrap().into()
    }
    #[tokio::test]
    async fn public_ui_has_strict_headers_and_no_provider_call() {
        let (r, _, c) = app();
        let response = r
            .oneshot(request("GET", "/", serde_json::Value::Null, None))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert!(response.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .contains("frame-ancestors 'none'"));
        assert_eq!(c.load(Ordering::SeqCst), 0);
    }
    #[tokio::test]
    async fn session_requires_auth() {
        let (r, _, _) = app();
        assert_eq!(
            r.oneshot(request(
                "GET",
                "/api/session",
                serde_json::Value::Null,
                None
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    #[tokio::test]
    async fn local_single_user_needs_no_pairing_and_can_open_settings_unconfigured() {
        let (router, _, root) = local_app();
        let session = router
            .clone()
            .oneshot(request(
                "GET",
                "/api/session",
                serde_json::Value::Null,
                None,
            ))
            .await
            .unwrap();
        assert_eq!(session.status(), StatusCode::OK);
        let body = to_bytes(session.into_body(), 1024 * 1024).await.unwrap();
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(value["identity"].is_null());
        assert_eq!(value["accounts"], serde_json::json!([]));

        let settings = router
            .clone()
            .oneshot(request(
                "GET",
                "/api/settings",
                serde_json::Value::Null,
                None,
            ))
            .await
            .unwrap();
        assert_eq!(settings.status(), StatusCode::OK);
        let body = to_bytes(settings.into_body(), 1024 * 1024).await.unwrap();
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["local_single_user"], true);
        let profiles = value["profiles"].as_array().unwrap();
        let preset = |name: &str| {
            profiles
                .iter()
                .find(|p| p["name"] == name && p["builtin"] == true)
                .unwrap()
        };
        assert_eq!(
            preset("ollama-cloud")["profile"]["api_key_env"],
            "OLLAMA_API_KEY"
        );
        assert!(preset("ollama")["profile"]["api_key_env"].is_null());
        assert_eq!(preset("zerogravity")["profile"]["kind"], "openai-text");

        let pair = router
            .oneshot(request(
                "POST",
                "/api/pair",
                serde_json::json!({"code":CODE}),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(pair.status(), StatusCode::CONFLICT);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn local_workspace_capabilities_expose_only_opaque_remote_target_descriptors() {
        let descriptor = RemoteWorkspaceTargetDescriptor {
            id: "rwt_public_fixture".into(),
            kind: "machine".into(),
            label: "Remote build host".into(),
            files: true,
            git: true,
            agents: false,
            expires_at: 123456789,
        };
        let (router, _, root) = local_app_at(HOST.parse().unwrap(), vec![descriptor.clone()]);
        let response = router
            .oneshot(request(
                "GET",
                "/api/workspace",
                serde_json::Value::Null,
                None,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 16 * 1024).await.unwrap();
        let text = String::from_utf8(body.to_vec()).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["enabled"], false);
        assert_eq!(value["targets"], serde_json::json!([descriptor]));
        let room = "ab".repeat(32);
        let device_key = "22".repeat(32);
        for secret in [
            "node_private_fixture",
            room.as_str(),
            "rvg_private_fixture",
            "ws_private_fixture",
            device_key.as_str(),
        ] {
            assert!(!text.contains(secret));
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn local_remote_workspace_routes_only_typed_target_reads() {
        let descriptor = RemoteWorkspaceTargetDescriptor {
            id: "rwt_public_fixture".into(),
            kind: "machine".into(),
            label: "Remote build host".into(),
            files: true,
            git: true,
            agents: false,
            expires_at: 123456789,
        };
        let (router, _, root) = local_app_at(HOST.parse().unwrap(), vec![descriptor.clone()]);

        let response = router
            .clone()
            .oneshot(request(
                "POST",
                "/api/workspace/target/capabilities",
                serde_json::json!({"target_id":descriptor.id}),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 16 * 1024).await.unwrap();
        let caps: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(caps["source_id"], "surface_remote_fixture");
        assert_eq!(caps["view_root"]["id"], "scope_remote_fixture");
        assert_eq!(caps["git_write"], false);
        assert_eq!(caps["terminals"], false);

        let response = router
            .clone()
            .oneshot(request(
                "POST",
                "/api/workspace/target/action",
                serde_json::json!({
                    "target_id":"rwt_public_fixture",
                    "command":{
                        "op":"view",
                        "source_id":"surface_remote_fixture",
                        "scope_id":"scope_remote_fixture",
                        "request":{"op":"file","path":"src/lib.rs"}
                    }
                }),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 16 * 1024).await.unwrap();
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["source_id"], "surface_remote_fixture");
        assert_eq!(value["scope_id"], "scope_remote_fixture");
        assert_eq!(value["result"]["kind"], "fixture");

        let response = router
            .clone()
            .oneshot(request(
                "POST",
                "/api/workspace/target/action",
                serde_json::json!({
                    "target_id":"rwt_public_fixture",
                    "command":{"op":"capabilities"}
                }),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        let response = router
            .oneshot(request(
                "POST",
                "/api/workspace/target/capabilities",
                serde_json::json!({
                    "target_id":"rwt_public_fixture",
                    "room":"forged-browser-route"
                }),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn local_settings_key_is_write_only_and_cannot_follow_a_moved_profile() {
        let (_, app, root) = local_app();
        let mut settings = local_settings_guard(&app).unwrap();
        let mut body = serde_json::json!({
            "name":"desk", "kind":"openai", "base_url":"https://example.invalid/v1",
            "auth":"key", "api_key":"fixture-not-a-key", "default_model":"fixture"
        });
        let draft = |s: &LocalSettingsState, body: &serde_json::Value| {
            connection_draft(s, serde_json::from_value(body.clone()).unwrap(), false)
        };
        let initial = draft(&settings, &body).unwrap();
        settings.file_config = initial.next;
        settings.profiles = settings.file_config.connections();
        let projection = serde_json::to_string(&settings_projection(&settings)).unwrap();
        assert!(!projection.contains("fixture-not-a-key") && !projection.contains("api_key_id"));
        body["api_key_env"] = "UNRELATED".into();
        assert!(draft(&settings, &body).is_err());
        body["api_key_env"] = serde_json::Value::Null;
        body["api_key"] = serde_json::Value::Null;
        body["auth"] = "keep".into();
        let kept = draft(&settings, &body).unwrap();
        assert_eq!(kept.profile.api_key_id, initial.profile.api_key_id);
        body["base_url"] = "https://other.invalid/v1".into();
        assert!(draft(&settings, &body).is_err());
        drop(settings);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn local_settings_default_requires_a_model_and_does_not_publish_partial_config() {
        let (router, _, root) = local_app();
        let response = router
            .clone()
            .oneshot(request(
                "POST",
                "/api/settings/profile",
                serde_json::json!({
                    "name":"empty",
                    "kind":"ollama",
                    "base_url":"http://127.0.0.1:11434",
                    "default_model":null,
                    "models":["candidate-only"],
                    "api_key_env":null,
                    "allow_insecure_http":false,
                    "make_default":true
                }),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let settings = router
            .oneshot(request(
                "GET",
                "/api/settings",
                serde_json::Value::Null,
                None,
            ))
            .await
            .unwrap();
        let body = to_bytes(settings.into_body(), 1024 * 1024).await.unwrap();
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(value["default_profile"].is_null());
        assert!(!value["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .any(|profile| profile["name"] == "empty"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn local_settings_register_default_without_dispatching_provider() {
        let (router, _, root) = local_app();
        let response = router
            .clone()
            .oneshot(request(
                "POST",
                "/api/settings/profile",
                serde_json::json!({
                    "name":"local-test",
                    "kind":"ollama",
                    "base_url":"http://127.0.0.1:11434",
                    "default_model":"fixture-model",
                    "models":["fixture-small"],
                    "api_key_env":"LOCAL_TEST_KEY",
                    "allow_insecure_http":false,
                    "make_default":true
                }),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let inspected = router
            .clone()
            .oneshot(request(
                "POST",
                "/api/settings/model",
                serde_json::json!({"name":"local-test"}),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(inspected.status(), StatusCode::OK);
        let body = to_bytes(inspected.into_body(), 1024 * 1024).await.unwrap();
        let detail: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(detail["info"]["id"], "fixture-model");
        assert_eq!(detail["local"]["protocol"], "ollama");
        // /api/tags cannot establish vision support. An absent encoder can rule it out.
        assert_eq!(
            detail["projected"]["image_input"],
            serde_json::json!((!cfg!(feature = "prompt-image")).then_some(false))
        );
        assert_eq!(detail["projected"]["audio_input"], false);
        assert!(detail["fresh"].is_null());
        assert!(!detail.to_string().contains("LOCAL_TEST_KEY"));
        let duplicate = router.clone().oneshot(request(
            "POST","/api/settings/profile",
            serde_json::json!({"name":"local-test","kind":"ollama","base_url":"http://127.0.0.1:11435",
                "default_model":"other-model","create_only":true}),None,
        )).await.unwrap();
        assert_eq!(duplicate.status(), StatusCode::CONFLICT);
        let session = router
            .oneshot(request(
                "GET",
                "/api/session",
                serde_json::Value::Null,
                None,
            ))
            .await
            .unwrap();
        let body = to_bytes(session.into_body(), 1024 * 1024).await.unwrap();
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["profile"], "local-test");
        assert_eq!(value["model"], "fixture-model");
        assert_eq!(value["identity"]["account_id"], "local-test");
        assert!(value["saved"].is_null());
        let config_text = std::fs::read_to_string(root.join("config.toml")).unwrap();
        assert!(config_text.contains("LOCAL_TEST_KEY"));
        assert!(!config_text.contains("__unconfigured"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn local_settings_ui_round_trips_shared_tui_preferences() {
        let (router, app, root) = local_app();
        let shell = root.join("native-shell").display().to_string();
        {
            let mut settings = local_settings_guard(&app).unwrap();
            let mut next = settings.file_config.clone();
            next.ui.terminal_shell = Some(shell.clone());
            next.ui.terminal.startup = config::ShellStartup::Login;
            publish_local_file_config(&mut settings, next).unwrap();
        }
        let response = router
            .clone()
            .oneshot(request(
                "POST",
                "/api/settings/ui",
                serde_json::json!({
                    "status_lines":[
                        {"region":"above-composer","items":["state"]},
                        {"region":"below-composer","items":["directory","branch"]},
                        {"region":"below-composer","items":["model","profile"]},
                        {"region":"fullscreen-status","items":["model","branch"]}
                    ],
                    "tui_mode":"fullscreen",
                    "theme":"dark",
                    "editor_padding_x":0,
                    "output_padding":0,
                    "autocomplete_max_visible":7,
                    "show_performance":true,
                    "show_ttft":true,
                    "show_waterfall":false,
                    "show_thinking":false,
                    "show_tool_calls":false
                }),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(value["ui"].get("terminal_shell").is_none());
        assert!(value["ui"].get("terminal").is_none());
        assert_eq!(value["ui"]["tui_mode"], "fullscreen");
        assert_eq!(value["ui"]["theme"], "dark");
        assert_eq!(value["ui"]["editor_padding_x"], 0);
        assert_eq!(value["ui"]["output_padding"], 0);
        assert_eq!(value["ui"]["autocomplete_max_visible"], 7);
        assert_eq!(value["ui"]["show_performance"], true);
        assert_eq!(value["ui"]["show_ttft"], true);
        assert_eq!(value["ui"]["show_waterfall"], false);
        assert_eq!(value["ui"]["show_thinking"], false);
        assert_eq!(value["ui"]["show_tool_calls"], false);
        assert_eq!(
            value["ui"]["status_lines"],
            serde_json::json!([
                {"region":"above-composer","items":["state"]},
                {"region":"below-composer","items":["directory","branch"]},
                {"region":"below-composer","items":["model","profile"]},
                {"region":"fullscreen-status","items":["model","branch"]}
            ])
        );

        let loaded = config::load(Some(&root.join("config.toml"))).unwrap();
        assert_eq!(loaded.ui.terminal_shell, Some(shell));
        assert_eq!(loaded.ui.terminal.startup, config::ShellStartup::Login);
        assert_eq!(loaded.ui.tui_mode, config::TuiMode::Fullscreen);
        assert_eq!(loaded.ui.theme, config::ThemeMode::Dark);
        assert_eq!(loaded.ui.autocomplete_max_visible, 7);
        assert!(loaded.ui.show_ttft);
        assert!(!loaded.ui.show_waterfall);
        assert!(!loaded.ui.show_thinking);
        assert!(!loaded.ui.show_tool_calls);

        let invalid = router
            .oneshot(request(
                "POST",
                "/api/settings/ui",
                serde_json::json!({
                    "status_lines":[
                        {"region":"below-composer","items":["model","model"]}
                    ],
                    "tui_mode":"inline",
                    "theme":"system",
                    "editor_padding_x":0,
                    "output_padding":0,
                    "autocomplete_max_visible":5,
                    "show_performance":true,
                    "show_ttft":false,
                    "show_waterfall":false,
                    "show_thinking":true,
                    "show_tool_calls":true
                }),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
        let loaded = config::load(Some(&root.join("config.toml"))).unwrap();
        assert_eq!(loaded.ui.status_lines.len(), 4);
        assert_eq!(
            loaded.ui.status_lines[1].items,
            vec![config::StatusItem::Directory, config::StatusItem::Branch]
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn paired_browser_cannot_mutate_local_settings() {
        let (router, _, _) = app();
        let cookie = paired(&router).await;
        for path in ["/api/settings/profile", "/api/settings/catalog"] {
            let denied = router
                .clone()
                .oneshot(request(
                    "POST",
                    path,
                    serde_json::json!({
                        "name":"test", "kind":"ollama", "base_url":"http://127.0.0.1:9",
                        "auth":"key", "api_key":"fixture-not-a-key"
                    }),
                    Some(&cookie),
                ))
                .await
                .unwrap();
            assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        }
        let response = router
            .oneshot(request(
                "GET",
                "/api/settings",
                serde_json::Value::Null,
                Some(&cookie),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[test]
    fn browser_origin_accepts_only_exact_loopback_http_origins() {
        let address: SocketAddr = HOST.parse().unwrap();
        let default = resolve_browser_origin(address, None).unwrap();
        assert_eq!(default.primary.authority, HOST);

        let forwarded =
            resolve_browser_origin(address, Some("http://127.0.0.1:18787".into())).unwrap();
        assert_eq!(forwarded.primary.authority, "127.0.0.1:18787");
        assert_ne!(forwarded.primary.cookie_name, default.primary.cookie_name);

        let localhost =
            resolve_browser_origin(address, Some("http://LOCALHOST:18787/".into())).unwrap();
        assert_eq!(localhost.primary.authority, "localhost:18787");

        assert_eq!(
            resolve_browser_origin("[::]:80".parse().unwrap(), None)
                .unwrap()
                .primary
                .authority,
            "[::1]"
        );
        for value in [
            "http://127.0.0.1:99999",
            "http://*.example:0",
            "http://0.0.0.0:0",
            "http://127.0.0.1:18787/#fragment",
            "https://127.0.0.1:18787",
            "http://192.168.1.10:18787",
            "http://user@127.0.0.1:18787",
            "http://127.0.0.1:18787/path",
            "http://127.0.0.1:18787/?query=1",
        ] {
            assert!(
                resolve_browser_origin(address, ["auto".into(), value.into()]).is_err(),
                "{value}"
            );
        }
    }

    #[tokio::test]
    async fn wildcard_uses_the_accepted_destination_and_selected_access_mode() {
        let listen = "0.0.0.0:49152".parse().unwrap();
        let policy = BrowserOrigins::automatic(
            listen,
            Some("Dev-Box"),
            "192.0.2.12 dev-box.example.ts.net dev.lan # ignore.example\n192.0.2.13 other.lan",
        );
        let (router, _, _) = paired_app_at(listen, Some(policy));
        let destination = "192.0.2.12:49152";
        let origin = format!("http://{destination}");
        let session = |origin: &str| {
            let mut req =
                request_at_origin("GET", "/api/session", serde_json::Value::Null, None, origin);
            req.extensions_mut().insert(ConnectInfo(WebDestination::new(
                destination.parse().unwrap(),
            )));
            req
        };
        for name in [
            &origin,
            "http://dev-box:49152",
            "http://dev-box.example.ts.net:49152",
            "http://dev.lan:49152",
        ] {
            assert_eq!(
                router
                    .clone()
                    .oneshot(session(name))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::UNAUTHORIZED,
                "{name}"
            );
        }
        for name in [
            "127.0.0.1:49152",
            "localhost:49152",
            "other.lan:49152",
            "ignore.example:49152",
            "dev-box:49153",
        ] {
            assert_eq!(
                router
                    .clone()
                    .oneshot(session(&format!("http://{name}")))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN,
                "{name}"
            );
        }
        let mut local = session("http://localhost:49152");
        local
            .extensions_mut()
            .insert(ConnectInfo(WebDestination::new(
                "127.0.0.1:49152".parse().unwrap(),
            )));
        assert_eq!(
            router.oneshot(local).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );

        let (pinned, _, _) = paired_app_at(
            listen,
            Some(resolve_browser_origin(listen, Some("http://Lab.Example:0".into())).unwrap()),
        );
        let req = session("http://lab.example:49152");
        assert_eq!(
            pinned.clone().oneshot(req).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            pinned.oneshot(session(&origin)).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );

        let (local, _, root) = local_app_at(listen, Vec::new());
        assert_eq!(
            local
                .clone()
                .oneshot(session(&origin))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        assert_eq!(
            local
                .oneshot(session("http://localhost:49152"))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn browser_origin_aliases_do_not_share_origins_or_pairing_cookies() {
        let address = "192.0.2.12:49152".parse().unwrap();
        const FIRST: &str = "http://dev.lan:49152";
        const SECOND: &str = "http://dev.example.ts.net:49152";
        let aliases = ["http://dev.lan:0", SECOND];
        let policy = resolve_browser_origin(address, aliases.map(String::from)).unwrap();
        let (router, _, _) = paired_app_at(address, Some(policy));
        let session = |origin: &str, cookie: Option<&str>| {
            request_at_origin(
                "GET",
                "/api/session",
                serde_json::Value::Null,
                cookie,
                origin,
            )
        };
        let send = |req| router.clone().oneshot(req);
        let numeric = "http://192.0.2.12:49152";
        assert_eq!(
            send(session(numeric, None)).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send(session(SECOND, None)).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        let pairing = || {
            request_at_origin(
                "POST",
                "/api/pair",
                serde_json::json!({"code": CODE}),
                None,
                FIRST,
            )
        };
        let mut mixed = pairing();
        mixed
            .headers_mut()
            .insert(header::ORIGIN, HeaderValue::from_static(SECOND));
        assert_eq!(send(mixed).await.unwrap().status(), StatusCode::FORBIDDEN);
        let response = send(pairing()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        assert_eq!(
            send(session(FIRST, Some(cookie))).await.unwrap().status(),
            StatusCode::OK
        );
        assert_eq!(
            send(session(SECOND, Some(cookie))).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );

        let policy = resolve_browser_origin(address, ["auto", SECOND].map(String::from)).unwrap();
        let (auto, _, _) = paired_app_at(address, Some(policy));
        for origin in [numeric, SECOND] {
            assert_eq!(
                auto.clone()
                    .oneshot(session(origin, None))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::UNAUTHORIZED
            );
        }
    }

    #[tokio::test]
    async fn explicit_browser_origin_supports_different_ssh_forward_port() {
        const FORWARDED: &str = "http://127.0.0.1:18787";
        let (router, state, _) = app_with_browser_origin(Some(FORWARDED));
        assert_eq!(state.0.browser.primary.authority, "127.0.0.1:18787");

        let response = router
            .clone()
            .oneshot(request_at_origin(
                "GET",
                "/",
                serde_json::Value::Null,
                None,
                FORWARDED,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let response = router
            .clone()
            .oneshot(request("GET", "/", serde_json::Value::Null, None))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "listener authority must not remain accepted after explicit browser-origin override"
        );

        let response = router
            .oneshot(request_at_origin(
                "POST",
                "/api/pair",
                serde_json::json!({"code":CODE}),
                None,
                FORWARDED,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .starts_with(&format!("{}=", state.0.browser.primary.cookie_name)));
    }

    #[tokio::test]
    async fn refuses_host_rebinding() {
        let (r, _, _) = app();
        let mut req = request("GET", "/", serde_json::Value::Null, None);
        req.headers_mut().insert(
            header::HOST,
            HeaderValue::from_static("attacker.invalid:8787"),
        );
        assert_eq!(
            r.oneshot(req).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
    }
    #[tokio::test]
    async fn rejects_other_port_origin() {
        let (r, _, _) = app();
        let mut req = request("POST", "/api/pair", serde_json::json!({"code":CODE}), None);
        req.headers_mut().insert(
            header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:9999"),
        );
        assert_eq!(
            r.oneshot(req).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
    }
    #[tokio::test]
    async fn rejects_originless_mutation() {
        let (r, _, _) = app();
        let mut req = request("POST", "/api/pair", serde_json::json!({"code":CODE}), None);
        req.headers_mut().remove(header::ORIGIN);
        assert_eq!(
            r.oneshot(req).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
    }
    #[tokio::test]
    async fn pairing_is_single_use() {
        let (r, _, _) = app();
        paired(&r).await;
        assert_eq!(
            r.oneshot(request(
                "POST",
                "/api/pair",
                serde_json::json!({"code":CODE}),
                None
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    #[tokio::test]
    async fn expired_pairing_is_refused() {
        let (r, s, _) = app();
        lock(&s.0.auth).pairing_expires = Instant::now();
        assert_eq!(
            r.oneshot(request(
                "POST",
                "/api/pair",
                serde_json::json!({"code":CODE}),
                None
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    #[tokio::test]
    async fn cookie_and_snapshot_do_not_expose_provider_secrets() {
        let (r, _, _) = app();
        let cookie = paired(&r).await;
        let res = r
            .oneshot(request(
                "GET",
                "/api/session",
                serde_json::Value::Null,
                Some(&cookie),
            ))
            .await
            .unwrap();
        let b = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
        assert_eq!(v["model"], "test-model");
        assert!(v.get("base_url").is_none() && v.get("api_key_env").is_none());
    }
    #[tokio::test]
    async fn duplicate_prompt_dispatches_once() {
        let (r, s, c) = app();
        let cookie = paired(&r).await;
        let command =
            serde_json::json!({"request_id":"id1","expected_revision":0,"prompt":"hello"});
        for _ in 0..2 {
            assert_eq!(
                r.clone()
                    .oneshot(request(
                        "POST",
                        "/api/prompts",
                        command.clone(),
                        Some(&cookie)
                    ))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::ACCEPTED
            );
        }
        for _ in 0..100 {
            if lock(&s.0.session.state).snapshot.pending.is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let (status, found) = agent_views::read_prompt_receipt(&r, "id1", Some(&cookie)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            found,
            serde_json::json!({"receipt":{"run_id":1,"revision":1,"state":"settled"}})
        );
        let (logout, _, _) = agent_views::json_response(
            &r,
            "POST",
            "/api/logout",
            serde_json::json!({}),
            Some(&cookie),
        )
        .await;
        assert_eq!(logout, StatusCode::OK);
        assert_eq!(
            agent_views::read_prompt_receipt(&r, "id1", Some(&cookie))
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(c.load(Ordering::SeqCst), 1);
        assert_eq!(lock(&s.0.session.state).snapshot.turns.len(), 1);
    }
    #[tokio::test]
    async fn cancelling_an_observed_prompt_cannot_cancel_a_reused_run_number() {
        use agent_views::json_response;

        let command =
            serde_json::json!({"request_id":"first","expected_revision":0,"prompt":"hello"});
        let (old, old_state, _) = app();
        let old_cookie = paired(&old).await;
        let (_, first, _) = json_response(
            &old,
            "POST",
            "/api/prompts",
            command.clone(),
            Some(&old_cookie),
        )
        .await;
        wait_settled(&old_state).await;
        let old_instance = lock(&old_state.0.session.state).snapshot.instance.clone();

        let (new, state, _) = app();
        let cookie = paired(&new).await;
        let execution = state.0.session.agent.lock().await;
        let (status, second, _) =
            json_response(&new, "POST", "/api/prompts", command, Some(&cookie)).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(first["run_id"], second["run_id"]);
        let instance = lock(&state.0.session.state).snapshot.instance.clone();
        assert_ne!(old_instance, instance);
        let cancel = |id, owner| serde_json::json!({"run_id":id,"expected_instance":owner});
        for wrong in [cancel(1, &old_instance), cancel(2, &instance)] {
            assert_eq!(
                json_response(&new, "POST", "/api/cancel", wrong, Some(&cookie))
                    .await
                    .0,
                StatusCode::CONFLICT
            );
        }
        let token = match lock(&state.0.session.state).running.clone().unwrap() {
            ForegroundRun::Web { cancel, .. } => cancel,
            #[cfg(target_os = "linux")]
            ForegroundRun::Input { .. } => panic!("expected a web run"),
        };
        assert!(!token.is_cancelled());
        let (status, response, _) = json_response(
            &new,
            "POST",
            "/api/cancel",
            cancel(1, &instance),
            Some(&cookie),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(response["cancellation_requested"], true);
        assert!(token.is_cancelled());
        drop(execution);
        wait_settled(&state).await;
    }

    #[tokio::test]
    async fn reused_id_for_different_input_conflicts() {
        let (r, _, _) = app();
        let cookie = paired(&r).await;
        for text in ["one", "two"] {
            let response = r
                .clone()
                .oneshot(request(
                    "POST",
                    "/api/prompts",
                    serde_json::json!({"request_id":"same","expected_revision":0,"prompt":text}),
                    Some(&cookie),
                ))
                .await
                .unwrap();
            assert_eq!(
                response.status(),
                if text == "one" {
                    StatusCode::ACCEPTED
                } else {
                    StatusCode::CONFLICT
                }
            );
        }
    }
    #[tokio::test]
    async fn stale_revision_does_not_dispatch() {
        let (r, _, c) = app();
        let cookie = paired(&r).await;
        assert_eq!(
            r.oneshot(request(
                "POST",
                "/api/prompts",
                serde_json::json!({"request_id":"bad","expected_revision":5,"prompt":"hello"}),
                Some(&cookie)
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::CONFLICT
        );
        assert_eq!(c.load(Ordering::SeqCst), 0);
    }
    #[tokio::test]
    async fn reset_is_revision_checked() {
        let (r, _, _) = app();
        let cookie = paired(&r).await;
        assert_eq!(
            r.oneshot(request(
                "POST",
                "/api/reset",
                serde_json::json!({"expected_revision":20}),
                Some(&cookie)
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::CONFLICT
        );
    }
    #[tokio::test]
    async fn logout_revokes_cookie() {
        let (r, _, _) = app();
        let cookie = paired(&r).await;
        r.clone()
            .oneshot(request(
                "POST",
                "/api/logout",
                serde_json::json!({}),
                Some(&cookie),
            ))
            .await
            .unwrap();
        assert_eq!(
            r.oneshot(request(
                "GET",
                "/api/session",
                serde_json::Value::Null,
                Some(&cookie)
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    #[tokio::test]
    async fn no_arbitrary_provider_fields_allowed() {
        let (r, _, c) = app();
        let cookie = paired(&r).await;
        assert_eq!(r.oneshot(request("POST","/api/prompts",serde_json::json!({"request_id":"x","expected_revision":0,"prompt":"hi","base_url":"https://attacker.invalid"}),Some(&cookie))).await.unwrap().status(),StatusCode::BAD_REQUEST);
        assert_eq!(c.load(Ordering::SeqCst), 0);
    }
    #[test]
    fn local_web_requires_owner_settings() {
        let calls = Arc::new(AtomicUsize::new(0));
        let a = Agent::builder()
            .model(Arc::new(Echo(calls)), AgentOptions::new("p", "m"))
            .build()
            .unwrap();
        let address = "0.0.0.0:8787".parse().unwrap();
        let scope = ApplicationScope {
            workspace_options: None,
            browser: resolve_browser_origin(address, None).unwrap(),
            pairing_code: CODE.to_owned(),
            local_owner_uid: None,
            owned_sessions_only: false,
            authority: Authority::LocalWeb,
            local_settings: None,
        };
        assert!(application_scoped(a, None, scope).is_err());
    }
    #[tokio::test]
    async fn forged_principal_and_credentials_are_not_prompt_fields() {
        for field in ["actor", "user_id", "api_key", "credential", "base_url"] {
            let (r, _, calls) = app();
            let cookie = paired(&r).await;
            let mut body =
                serde_json::json!({"request_id":"x","expected_revision":0,"prompt":"hi"});
            body[field] = serde_json::json!("forged");
            let response = r
                .oneshot(request("POST", "/api/prompts", body, Some(&cookie)))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
            assert_eq!(calls.load(Ordering::SeqCst), 0);
        }
    }
    #[tokio::test]
    async fn unauthorized_account_does_not_fallback_to_default() {
        let (r, _, calls) = app();
        let cookie = paired(&r).await;
        let response=r.oneshot(request("POST","/api/prompts",serde_json::json!({"request_id":"x","expected_revision":0,"prompt":"hi","account_id":"someone-else","model":"test-model"}),Some(&cookie))).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
    #[tokio::test]
    async fn alternate_granted_account_records_actual_actor_and_payer() {
        let (r, state, default_calls) = app();
        let cookie = paired(&r).await;
        let calls = Arc::new(AtomicUsize::new(0));
        let account = aw_agent_core::AccountDescriptor {
            id: "team".into(),
            owner: aw_agent_core::AccountOwner::Server("owner".into()),
            payer: aw_agent_core::BillingOwner::Shared("team-budget".into()),
            credential_custody: aw_agent_core::CredentialCustody::Server("local".into()),
            credential_version: None,
            inference_executor: "local".into(),
            allowed_models: std::collections::BTreeSet::from(["team-model".into()]),
            grants: std::collections::BTreeSet::from([state.0.session.actor.clone()]),
            shared_with_all_authenticated: false,
        };
        state
            .0
            .session
            .accounts
            .register(account, Arc::new(Echo(calls.clone())))
            .unwrap();
        let response=r.clone().oneshot(request("POST","/api/prompts",serde_json::json!({"request_id":"x","expected_revision":0,"prompt":"hi","account_id":"team","model":"team-model"}),Some(&cookie))).await.unwrap();
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        for _ in 0..100 {
            if lock(&state.0.session.state).snapshot.pending.is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        assert_eq!(default_calls.load(Ordering::SeqCst), 0);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let s = lock(&state.0.session.state);
        let identity = &s.snapshot.turns[0].invocations[0].identity;
        assert_eq!(identity.actor, state.0.session.actor);
        assert_eq!(identity.account_id, "team");
        assert_eq!(
            identity.payer,
            aw_agent_core::BillingOwner::Shared("team-budget".into())
        );
    }
    #[tokio::test]
    async fn account_listing_omits_another_personal_account() {
        let (r, state, _) = app();
        let cookie = paired(&r).await;
        let other = aw_agent_core::PrincipalId::new("other").unwrap();
        state
            .0
            .session
            .accounts
            .register(
                aw_agent_core::AccountDescriptor::personal("hidden", other, "local", ["m".into()]),
                Arc::new(Echo(Arc::new(AtomicUsize::new(0)))),
            )
            .unwrap();
        let response = r
            .oneshot(request(
                "GET",
                "/api/accounts",
                serde_json::Value::Null,
                Some(&cookie),
            ))
            .await
            .unwrap();
        let data = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        assert!(!String::from_utf8_lossy(&data).contains("hidden"));
    }
    #[tokio::test]
    async fn reset_does_not_acknowledge_unknown_effects() {
        let (r, state, _) = app();
        let cookie = paired(&r).await;
        lock(&state.0.session.state).snapshot.needs_reconciliation = true;
        let response = r
            .clone()
            .oneshot(request(
                "POST",
                "/api/reset",
                serde_json::json!({"expected_revision":0}),
                Some(&cookie),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(lock(&state.0.session.state).snapshot.needs_reconciliation);
        let revision = lock(&state.0.session.state).snapshot.revision;
        let response = r
            .clone()
            .oneshot(request(
                "POST",
                "/api/acknowledge",
                serde_json::json!({"expected_revision":revision,"confirmed_inspected":false}),
                Some(&cookie),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let legacy = r
            .oneshot(request(
                "POST",
                "/api/acknowledge",
                serde_json::json!({"expected_revision":revision,"confirmed_inspected":true}),
                Some(&cookie),
            ))
            .await
            .unwrap();
        assert_eq!(legacy.status(), StatusCode::OK);
        assert!(!lock(&state.0.session.state).snapshot.needs_reconciliation);
    }

    fn persistent_app() -> (Router, AppState, Arc<AtomicUsize>, PersistentSession) {
        let calls = Arc::new(AtomicUsize::new(0));
        let agent = Agent::builder()
            .model(
                Arc::new(Echo(calls.clone())),
                AgentOptions::new("fixture", "test-model"),
            )
            .build()
            .unwrap();
        let (r, s, persistent) = persistent_agent_app(agent);
        (r, s, calls, persistent)
    }

    fn persistent_fixture(agent: &Agent) -> PersistentSession {
        let store = aw_store::SessionStore::in_memory().unwrap();
        let binding = aw_store::SessionBinding {
            working_directory: "/fixture".into(),
            tool_root: "/fixture".into(),
            system_prompt: String::new(),
            profile_hint: "fixture".into(),
            model_hint: "test-model".into(),
            destination_fingerprint: "0".repeat(64),
        };
        PersistentSession::create(
            store,
            agent.actor().clone(),
            binding,
            "saved browser fixture",
        )
        .unwrap()
    }

    fn persistent_agent_app(agent: Agent) -> (Router, AppState, PersistentSession) {
        let persistent = persistent_fixture(&agent);
        let (r, s) =
            application_with_state(agent, Some(persistent.clone()), HOST.parse().unwrap(), CODE)
                .unwrap();
        (r, s, persistent)
    }
    #[tokio::test]
    async fn acknowledgement_does_not_reactivate_a_poisoned_web_owner() -> Result<()> {
        use crate::actor_owner::{ActorOperation, Service, RESTART_REQUIRED};
        use agent_views::json_response;

        let (router, app, calls, p) = persistent_app();
        let cookie = paired(&router).await;
        let mut agent = app.0.session.agent.lock().await;
        let owner = Service::attach_for_agent(
            p.store.clone(),
            p.handle.session_id(),
            &p.handle.branch()?.id,
            &agent,
        )?;
        *lock(&app.0.session.web_actor) = Some(owner.clone());
        // Fail the Runtime claim before dispatch, then dispose of its durable fact.
        let input = owner.submit_bound_text(&agent, "original")?.admission;
        owner.bound_tool_controller().update_pending(
            owner.bound_actor_key(),
            input.message_id,
            "changed".into(),
            0,
            input.turn_id,
        )?;
        assert!(owner.run_once(&mut agent, |_| Ok(())).await.is_err());
        drop(agent);
        owner.operate_bound(ActorOperation::InspectInput {
            request_id: input.request_id,
            note: "inspected failed claim".into(),
        })?;
        lock(&app.0.session.state).snapshot.needs_reconciliation = true;
        let (status, inspected, _) = json_response(
            &router,
            "POST",
            "/api/acknowledge",
            serde_json::json!({"expected_revision":0,"confirmed_inspected":true}),
            Some(&cookie),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{inspected}");
        assert!(!p.view()?.history.needs_reconciliation);
        assert_eq!(inspected["needs_reconciliation"], true);
        assert_eq!(inspected["last_error"], RESTART_REQUIRED);
        let (status, refused, _) = json_response(
            &router,
            "POST",
            "/api/prompts",
            saved_prompt(&app, "after-inspection"),
            Some(&cookie),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(refused["error"], RESTART_REQUIRED);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        Ok(())
    }

    #[tokio::test]
    async fn paired_budgets_require_state_and_retry_limits_survive_new_session() -> Result<()> {
        let config = config::parse(
            "[[chat_budget]]\nscope='store'\nattempts=2\n\
             [model_policy.organization.scheduled_retry_limits]\nmax_attempts=1",
            None,
        )?;
        assert!(matches!(
            WebSession::configured(None, &config),
            Err(Error::Denied(_))
        ));
        let agent = Agent::builder()
            .model(
                Arc::new(Echo(Arc::default())),
                AgentOptions::new("fixture", "test-model"),
            )
            .build()?;
        let p = persistent_fixture(&agent);
        let session = WebSession::configured(Some(p.clone()), &config)?;
        let (router, app) = application_with_workspace_origin(
            agent,
            session,
            None,
            HOST.parse().unwrap(),
            CODE,
            None,
        )?;
        let cookie = paired(&router).await;
        for id in ["first", "second"] {
            if id == "second" {
                let revision = lock(&app.0.session.state).snapshot.revision;
                let _ = change_view(&app, revision, ViewChange::New).await.unwrap();
            }
            let body = saved_prompt(&app, id);
            let response = router
                .clone()
                .oneshot(request("POST", "/api/prompts", body, Some(&cookie)))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::ACCEPTED);
            wait_settled(&app).await;
        }
        let events = p.store.commit_events_after(&p.actor, 0, 128)?;
        let mut count = 0;
        for event in events.iter().filter(|e| e.kind == "llm.attempt_admitted") {
            let op = p.store.durable_operation(&p.actor, &event.entity_id)?;
            assert_eq!(op.retry_policy.max_attempts, 1);
            count += 1;
        }
        assert_eq!(count, 2);
        Ok(())
    }

    #[tokio::test]
    async fn logout_revokes_delegated_browser_authority() {
        let (router, state, _, persistent) = persistent_app();
        let cookie = paired(&router).await;
        let recipient = PrincipalId::new("unix:62002").unwrap();
        persistent.store.current_user(&recipient).unwrap();
        let session_id = persistent.handle.session_id().to_owned();
        let branch = persistent.handle.branch().unwrap();
        let evidence = persistent
            .store
            .authorize_session_participation(
                &persistent.actor,
                &session_id,
                aw_store::SessionParticipationAction::View,
            )
            .unwrap();
        let parent = delegation::ParentAuthority::Session {
            owner_membership_epoch: evidence.membership_epoch,
            audience_epoch: evidence.audience_epoch,
        };
        let binding = delegation::Binding {
            owner: persistent.actor.clone(),
            recipient,
            source_id: persistent.store.store_id().unwrap(),
            site: "local-web".into(),
            resource: delegation::Resource::AgentBranch {
                store_id: persistent.store.store_id().unwrap(),
                session_id,
                branch_id: branch.id,
            },
            parent: parent.clone(),
        };
        let (issued, witness) = {
            let mut grants = lock(&state.0.delegation);
            let issued = grants
                .grant(&persistent.store, binding.clone(), Duration::from_secs(90))
                .unwrap();
            let witness = grants
                .authorize(&persistent.store, &issued.id, &binding)
                .unwrap();
            (issued, witness)
        };

        let response = router
            .oneshot(request(
                "POST",
                "/api/logout",
                serde_json::json!({}),
                Some(&cookie),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let grants = lock(&state.0.delegation);
        assert!(grants
            .revalidate(&persistent.store, &witness, &parent)
            .is_err());
        assert!(grants
            .authorize(&persistent.store, &issued.id, &binding)
            .is_err());
    }

    async fn wait_settled(s: &AppState) {
        for _ in 0..300 {
            if lock(&s.0.session.state).snapshot.pending.is_none() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        panic!("fixture run did not settle");
    }
    fn saved_prompt(s: &AppState, id: &str) -> serde_json::Value {
        let state = lock(&s.0.session.state);
        let saved = state.snapshot.saved.as_ref().unwrap();
        serde_json::json!({"request_id":id,"expected_revision":state.snapshot.revision,"session_id":saved.session_id,"branch_id":saved.branch_id,"prompt":"saved hello"})
    }
    #[tokio::test]
    async fn persistent_browser_preserves_authored_tool_origin_live_and_settled() {
        use aw_agent_core::{
            AuthoredReadScope, ModelFuture, ModelReply, NativeReadPort, Role, Tool, ToolCall,
            ToolContext, ToolEffect, ToolFuture, ToolOutput, ToolSpec, ToolStatus,
        };
        use serde_json::{json, Value};
        use std::sync::OnceLock;
        use tokio::sync::Notify;

        struct Script;
        impl Provider for Script {
            fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
                intent.text(true)
            }

            fn invoke<'a>(
                &'a self,
                call: ModelCall<'a>,
                out: &'a mut ModelOutput<'_>,
            ) -> ModelFuture<'a> {
                let messages = call.request().messages();
                Box::pin(async move {
                    if messages
                        .last()
                        .is_some_and(|message| message.role == Role::Tool)
                    {
                        assert_eq!(
                            messages.last().unwrap().tool_call_id.as_deref(),
                            Some("parent-1")
                        );
                        assert_eq!(
                            messages
                                .iter()
                                .filter(|message| message.role == Role::Tool)
                                .count(),
                            1
                        );
                        out.text("done")?;
                        Ok(ModelReply::answer(Default::default()))
                    } else {
                        ModelReply::calls(
                            vec![ToolCall {
                                id: "parent-1".into(),
                                name: "parent_read".into(),
                                arguments: json!({}),
                            }],
                            Default::default(),
                        )
                    }
                })
            }
        }
        fn spec(name: &str) -> ToolSpec {
            ToolSpec {
                name: name.into(),
                description: "fixture".into(),
                parameters: json!({"type":"object"}),
                effect: ToolEffect::Read,
            }
        }
        struct Parent(OnceLock<Arc<AuthoredReadScope>>);
        impl Tool for Parent {
            fn spec(&self) -> ToolSpec {
                spec("parent_read")
            }
            fn validate(&self, _: &Value) -> Result<()> {
                Ok(())
            }
            fn authored_read_scope(&self) -> Option<Arc<AuthoredReadScope>> {
                self.0.get().cloned()
            }
            fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
                Box::pin(async { Err(Error::Denied("scoped dispatch required")) })
            }
            fn execute_with_read<'a>(
                &'a self,
                _: ToolContext,
                _: &'a Value,
                port: &'a mut NativeReadPort<'_>,
            ) -> ToolFuture<'a> {
                Box::pin(async move { port.call("leaf_read", json!({})).await })
            }
        }
        struct Leaf {
            entered: Arc<Notify>,
            release: Arc<Notify>,
        }
        impl Tool for Leaf {
            fn spec(&self) -> ToolSpec {
                spec("leaf_read")
            }
            fn validate(&self, _: &Value) -> Result<()> {
                Ok(())
            }
            fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
                Box::pin(async move {
                    self.entered.notify_one();
                    self.release.notified().await;
                    Ok(ToolOutput::text("child fact"))
                })
            }
        }

        let parent = Arc::new(Parent(OnceLock::new()));
        let entered = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let mut agent = Agent::builder()
            .model(Arc::new(Script), AgentOptions::new("fixture", "test-model"))
            .build()
            .unwrap();
        agent.register_host_tool(parent.clone()).unwrap();
        agent
            .register_host_tool(Arc::new(Leaf {
                entered: entered.clone(),
                release: release.clone(),
            }))
            .unwrap();
        assert!(parent
            .0
            .set(
                agent
                    .tool_binding_authority()
                    .authorize_authored_read("parent_read", "leaf_read")
                    .unwrap()
            )
            .is_ok());
        let (router, state, persistent) = persistent_agent_app(agent);
        let cookie = paired(&router).await;
        let response = router
            .clone()
            .oneshot(request(
                "POST",
                "/api/prompts",
                saved_prompt(&state, "authored"),
                Some(&cookie),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        tokio::time::timeout(Duration::from_secs(5), entered.notified())
            .await
            .expect("child should enter original Tool");

        async fn browser_snapshot(router: &Router, cookie: &str) -> Value {
            let response = router
                .clone()
                .oneshot(request("GET", "/api/session", Value::Null, Some(cookie)))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            serde_json::from_slice(
                &to_bytes(response.into_body(), 4 * 1024 * 1024)
                    .await
                    .unwrap(),
            )
            .unwrap()
        }
        let live = browser_snapshot(&router, &cookie).await;
        let records = live["pending"]["tool_records"].as_array().unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["call"]["id"], "parent-1");
        let child = &records[1];
        assert_eq!(child["status"], "running");
        assert!(child.get("call").is_none());
        let authored = &child["authored_call_v1"];
        assert_eq!(authored["call"]["name"], "leaf_read");
        assert_eq!(authored["origin"]["parent_call_id"], "parent-1");
        assert_eq!(
            authored["origin"]["source"],
            json!(aw_agent_core::ToolSourceEvidence::trusted_host())
        );
        let origin = authored.clone();

        release.notify_one();
        tokio::time::timeout(Duration::from_secs(5), async {
            while lock(&state.0.session.state).snapshot.pending.is_some() {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .expect("original Turn should settle");
        let settled = browser_snapshot(&router, &cookie).await;
        let records = settled["turns"][0]["tool_records"].as_array().unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[1]["authored_call_v1"], origin);
        assert_eq!(records[1]["status"], "succeeded");
        assert_eq!(records[1]["output"]["content"], "child fact");
        let history = persistent.handle.view().unwrap().history;
        let receipt = &history.turns[0].tool_records[1];
        assert_eq!(receipt.status, ToolStatus::Succeeded);
        assert_eq!(serde_json::to_value(receipt).unwrap(), records[1]);
    }

    #[tokio::test]
    async fn persistent_send_requires_exact_session_and_branch() {
        let (r, _, calls, _) = persistent_app();
        let cookie = paired(&r).await;
        let response = r
            .oneshot(request(
                "POST",
                "/api/prompts",
                serde_json::json!({"request_id":"missing","expected_revision":0,"prompt":"hello"}),
                Some(&cookie),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
    #[tokio::test]
    async fn persistent_send_is_in_tree_and_receipt_before_retry() {
        let (r, s, calls, p) = persistent_app();
        let cookie = paired(&r).await;
        let body = saved_prompt(&s, "req1");
        assert_eq!(
            r.clone()
                .oneshot(request("POST", "/api/prompts", body.clone(), Some(&cookie)))
                .await
                .unwrap()
                .status(),
            StatusCode::ACCEPTED
        );
        wait_settled(&s).await;
        assert_eq!(
            p.store.tree(&p.actor, p.handle.session_id()).unwrap().len(),
            3
        );
        assert_eq!(
            r.oneshot(request("POST", "/api/prompts", body, Some(&cookie)))
                .await
                .unwrap()
                .status(),
            StatusCode::ACCEPTED
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
    #[tokio::test]
    async fn persistent_new_keeps_history_and_receipt() {
        let (r, s, calls, p) = persistent_app();
        let cookie = paired(&r).await;
        let body = saved_prompt(&s, "req1");
        r.clone()
            .oneshot(request("POST", "/api/prompts", body.clone(), Some(&cookie)))
            .await
            .unwrap();
        wait_settled(&s).await;
        let (rev, instance) = {
            let state = lock(&s.0.session.state);
            (state.snapshot.revision, state.snapshot.instance.clone())
        };
        let query = serde_json::json!({
            "expected_instance": instance, "expected_revision": rev,
            "session_id": body["session_id"], "branch_id": body["branch_id"],
            "filter": "mine", "search": "hello"
        });
        let path = "/api/prompts/history";
        let (status, page, _) =
            agent_views::json_response(&r, "POST", path, query.clone(), Some(&cookie)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            page,
            serde_json::json!({
                "matches": [{"turn_index": 0, "message_index": 0, "origin": "human"}], "more":false
            })
        );
        // Matching revision and saved head alone do not prove the displayed inputs.
        lock(&s.0.session.state).snapshot.turns[0].prompt.push('!');
        let stale = r
            .clone()
            .oneshot(request("POST", path, query.clone(), Some(&cookie)))
            .await
            .unwrap();
        assert_eq!(stale.status(), StatusCode::CONFLICT);
        assert_eq!(
            r.clone()
                .oneshot(request(
                    "POST",
                    "/api/reset",
                    serde_json::json!({"expected_revision":rev}),
                    Some(&cookie)
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        let stale = r
            .clone()
            .oneshot(request("POST", path, query, Some(&cookie)))
            .await
            .unwrap();
        assert_eq!(stale.status(), StatusCode::CONFLICT);
        assert_eq!(p.store.list(&p.actor).unwrap().len(), 2);
        let (status, found) = agent_views::read_prompt_receipt(&r, "req1", Some(&cookie)).await;
        assert_eq!(status, StatusCode::OK);
        let receipt = &found["receipt"];
        assert_eq!(receipt["state"], "settled");
        assert_eq!(receipt["session_id"], body["session_id"]);
        assert_eq!(receipt["branch_id"], body["branch_id"]);
        let selected = lock(&s.0.session.state).snapshot.saved.clone().unwrap();
        assert_ne!(receipt["session_id"], selected.session_id);
        assert_ne!(receipt["branch_id"], selected.branch_id);
        assert_eq!(
            r.oneshot(request("POST", "/api/prompts", body, Some(&cookie)))
                .await
                .unwrap()
                .status(),
            StatusCode::ACCEPTED
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
    #[tokio::test]
    async fn persistent_fork_is_view_change_not_execution() {
        let (r, s, calls, p) = persistent_app();
        let cookie = paired(&r).await;
        let res = r
            .oneshot(request(
                "POST",
                "/api/fork",
                serde_json::json!({"expected_revision":0,"name":"alternative"}),
                Some(&cookie),
            ))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            lock(&s.0.session.state)
                .snapshot
                .saved
                .as_ref()
                .unwrap()
                .branch_name,
            "alternative"
        );
        assert_eq!(
            p.store
                .branches(&p.actor, p.handle.session_id())
                .unwrap()
                .len(),
            2
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
    #[tokio::test]
    async fn persistent_checkpoint_is_explicit_and_revision_guarded() {
        let (r, s, calls, _) = persistent_app();
        let cookie = paired(&r).await;
        assert_eq!(
            r.clone()
                .oneshot(request(
                    "POST",
                    "/api/checkpoint",
                    serde_json::json!({"expected_revision":99,"summary":"bad stale"}),
                    Some(&cookie)
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            r.oneshot(request(
                "POST",
                "/api/checkpoint",
                serde_json::json!({"expected_revision":0,"summary":"Reviewed requirements only"}),
                Some(&cookie)
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::OK
        );
        assert!(lock(&s.0.session.state).snapshot.context_checkpoint);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
    #[tokio::test]
    async fn persisted_session_apis_still_require_pairing() {
        let (r, _, _, _) = persistent_app();
        for path in [
            "/api/sessions",
            "/api/branches",
            "/api/tree",
            "/api/export",
            "/api/usage",
        ] {
            assert_eq!(
                r.clone()
                    .oneshot(request("GET", path, serde_json::Value::Null, None))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::UNAUTHORIZED
            );
        }
    }
    #[tokio::test]
    async fn persistent_list_does_not_export_private_binding_fields() {
        let (r, _, _, _) = persistent_app();
        let cookie = paired(&r).await;
        let response = r
            .oneshot(request(
                "GET",
                "/api/sessions",
                serde_json::Value::Null,
                Some(&cookie),
            ))
            .await
            .unwrap();
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(
            !text.contains("destination_fingerprint")
                && !text.contains("system_prompt")
                && !text.contains("api_key_env")
        );
    }

    #[cfg(feature = "surfaces")]
    struct SurfaceFixture(std::path::PathBuf);
    #[cfg(feature = "surfaces")]
    impl SurfaceFixture {
        fn new() -> Self {
            use std::os::unix::fs::DirBuilderExt;
            let p =
                std::env::temp_dir().join(format!("aw-web-surface-{}", random_token().unwrap()));
            std::fs::DirBuilder::new().mode(0o700).create(&p).unwrap();
            std::fs::write(p.join("sample.rs"), "<script>not HTML</script>\n").unwrap();
            Self(p)
        }
        fn options(&self) -> WorkspaceOptions {
            WorkspaceOptions {
                root: self.0.clone(),
                git: std::env::var_os("AW_GIT")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("/usr/bin/git")),
                bash: std::path::PathBuf::from("/bin/bash"),
                actor: "not-a-browser-supplied-actor".into(),
                allow_terminals: false,
                sites: vec![
                    aw_surfaces::Site::new("docs", "Docs", "https://docs.example.test/").unwrap(),
                ],
            }
        }
    }
    #[cfg(feature = "surfaces")]
    impl Drop for SurfaceFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[cfg(feature = "surfaces")]
    fn surface_app() -> (Router, AppState, Arc<AtomicUsize>, SurfaceFixture) {
        let root = SurfaceFixture::new();
        let calls = Arc::new(AtomicUsize::new(0));
        let agent = Agent::builder()
            .model(
                Arc::new(Echo(calls.clone())),
                AgentOptions::new("fixture", "test-model"),
            )
            .build()
            .unwrap();
        let options = root.options();
        let (r, s) =
            application_with_workspace(agent, None, Some(options), HOST.parse().unwrap(), CODE)
                .unwrap();
        (r, s, calls, root)
    }
    #[cfg(feature = "surfaces")]
    mod scoped_surfaces {
        use super::*;

        async fn reply(
            router: &Router,
            cookie: &str,
            body: serde_json::Value,
        ) -> (StatusCode, serde_json::Value) {
            workspace_post(router, cookie, "/api/workspace/action", body).await
        }
        async fn workspace_post(
            router: &Router,
            cookie: &str,
            path: &str,
            body: serde_json::Value,
        ) -> (StatusCode, serde_json::Value) {
            let response = router
                .clone()
                .oneshot(request("POST", path, body, Some(cookie)))
                .await
                .unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), 5 * 1024 * 1024)
                .await
                .unwrap();
            (status, serde_json::from_slice(&bytes).unwrap())
        }
        async fn capabilities(router: &Router, cookie: &str) -> (StatusCode, serde_json::Value) {
            let response = router
                .clone()
                .oneshot(request(
                    "GET",
                    "/api/workspace",
                    serde_json::Value::Null,
                    Some(cookie),
                ))
                .await
                .unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), 16384).await.unwrap();
            (status, serde_json::from_slice(&bytes).unwrap())
        }
        fn view(
            caps: &serde_json::Value,
            scope: &str,
            request: serde_json::Value,
        ) -> serde_json::Value {
            serde_json::json!({"op":"view","source_id":caps["source_id"],"scope_id":scope,"request":request})
        }
        fn git(root: &std::path::Path, args: &[&str]) -> String {
            let program = std::env::var_os("AW_GIT").expect("pinned shell provides AW_GIT");
            let output = std::process::Command::new(program)
                .arg("-C")
                .arg(root)
                .args(args)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap().trim().into()
        }

        #[tokio::test]
        async fn exact_source_scope_and_resource_errors_leave_authorized_files_usable() {
            let (router, state, calls, _root) = surface_app();
            let cookie = paired(&router).await;
            let before = serde_json::to_value(&lock(&state.0.session.state).snapshot).unwrap();
            let (status, catalog) = capabilities(&router, &cookie).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(catalog["instance"], before["instance"]);
            assert!(catalog["draft_scope"].is_null());
            let caps = &catalog["capabilities"];
            let scope = caps["view_root"]["id"].as_str().unwrap();
            assert_ne!(scope, "root");
            assert_eq!(catalog["git_snapshots"], false);
            let head = serde_json::json!({"source_id":caps["source_id"],"scope_id":scope,
                "request":{"op":"snapshot_head"}});
            assert_eq!(
                workspace_post(&router, &cookie, "/api/workspace/git-snapshot", head)
                    .await
                    .0,
                StatusCode::FORBIDDEN
            );
            let _held_agent = state.0.session.agent.lock().await;
            let (status, file) = reply(
                &router,
                &cookie,
                view(
                    caps,
                    scope,
                    serde_json::json!({"op":"file","path":"sample.rs"}),
                ),
            )
            .await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(file["source_id"], caps["source_id"]);
            assert_eq!(file["scope_id"], scope);
            assert_eq!(file["result"]["context"], scope);
            assert_eq!(file["result"]["text"], "<script>not HTML</script>\n");
            let mut stale = view(
                caps,
                scope,
                serde_json::json!({"op":"file","path":"sample.rs"}),
            );
            stale["source_id"] = "prior_owner".into();
            let (status, error) = reply(&router, &cookie, stale).await;
            assert_eq!(status, StatusCode::FORBIDDEN);
            assert_eq!(error["code"], "source_changed");
            let (status, error) = reply(
                &router,
                &cookie,
                view(caps, "root", serde_json::json!({"op":"files"})),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN);
            assert_eq!(error["code"], "scope_denied");
            let (status, error) = reply(
                &router,
                &cookie,
                view(
                    caps,
                    scope,
                    serde_json::json!({"op":"file","path":"../outside"}),
                ),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN);
            assert_eq!(error["code"], "read_denied");
            assert_eq!(
                reply(
                    &router,
                    &cookie,
                    view(
                        caps,
                        scope,
                        serde_json::json!({"op":"file","path":"sample.rs"})
                    )
                )
                .await
                .0,
                StatusCode::OK
            );
            for request in [
                serde_json::json!({"op":"file","path":"sample.rs","root":"/other"}),
                serde_json::json!({"op":"terminal_start","request_id":"x","confirmed":true,"rows":24,"cols":80}),
                serde_json::json!({"op":"git_list","mode":"changes","context":"root"}),
                serde_json::json!({"op":"snapshot_head"}),
            ] {
                assert_eq!(
                    reply(&router, &cookie, view(caps, scope, request)).await.0,
                    StatusCode::BAD_REQUEST
                );
            }
            assert_eq!(
                serde_json::to_value(&lock(&state.0.session.state).snapshot).unwrap(),
                before
            );
            assert_eq!(calls.load(Ordering::SeqCst), 0);
        }

        fn file_owner() -> (Router, AppState, Arc<AtomicUsize>, SurfaceFixture) {
            let root = SurfaceFixture::new();
            let (_, local) = local_fixture(root.0.clone(), Vec::new());
            let calls = Arc::new(AtomicUsize::new(0));
            let agent = Agent::builder()
                .model(
                    Arc::new(Echo(calls.clone())),
                    AgentOptions::new("fixture", "test-model"),
                )
                .build()
                .unwrap();
            let (router, state) = application_scoped(
                agent,
                None,
                ApplicationScope {
                    workspace_options: Some(root.options()),
                    browser: resolve_browser_origin(HOST.parse().unwrap(), None).unwrap(),
                    pairing_code: CODE.to_owned(),
                    local_owner_uid: None,
                    owned_sessions_only: false,
                    authority: Authority::LocalWeb,
                    local_settings: Some(local),
                },
            )
            .unwrap();
            (router, state, calls, root)
        }

        #[tokio::test]
        async fn file_question_checks_the_whole_version_and_the_reviewed_bytes() {
            let (router, state, calls, root) = file_owner();
            let (_, catalog) = capabilities(&router, "").await;
            let caps = &catalog["capabilities"];
            let scope = catalog["draft_scope"].as_str().unwrap();
            let path = root.0.join("sample.rs");
            let text = "abc雪\r\nother";
            std::fs::write(&path, text).unwrap();
            let (_, file) = reply(
                &router,
                "",
                view(
                    caps,
                    scope,
                    serde_json::json!({"op":"file","path":"sample.rs"}),
                ),
            )
            .await;
            let identity = lock(&state.0.session.state)
                .snapshot
                .identity
                .clone()
                .unwrap();
            let submit = |prompt: &str| {
                router.clone().oneshot(request(
                    "POST",
                    "/api/prompts",
                    serde_json::json!({
                        "request_id":"question", "expected_revision":0, "prompt":prompt,
                        "account_id":identity.account_id, "model":identity.model,
                        "reviewed_file":{"source_id":caps["source_id"], "scope_id":scope,
                            "path":"sample.rs", "sha256":file["result"]["file_sha256"],
                            "start":3, "end":6}
                    }),
                    None,
                ))
            };
            assert_eq!(
                submit("Explain\nabc").await.unwrap().status(),
                StatusCode::CONFLICT
            );
            std::fs::write(&path, "abc雪\r\nchanged elsewhere").unwrap();
            assert_eq!(
                submit("Explain\n雪").await.unwrap().status(),
                StatusCode::CONFLICT
            );
            assert_eq!(calls.load(Ordering::SeqCst), 0);
            std::fs::write(&path, text).unwrap();
            assert_eq!(
                submit("Explain\n雪").await.unwrap().status(),
                StatusCode::ACCEPTED
            );
        }

        #[tokio::test]
        async fn start_here_checks_the_original_directory_before_admission() {
            let (router, state, calls, root) = file_owner();
            let (_, catalog) = capabilities(&router, "").await;
            let scope = catalog["draft_scope"].as_str().unwrap();
            assert_eq!(scope, catalog["capabilities"]["view_root"]["id"]);
            let submit = |expected| {
                router.clone().oneshot(request(
                    "POST",
                    "/api/prompts",
                    serde_json::json!({"request_id":"here","expected_revision":0,
                        "prompt":"hello","expected_draft_scope":expected}),
                    None,
                ))
            };
            assert_eq!(submit("root").await.unwrap().status(), StatusCode::CONFLICT);
            local_settings_guard(&state).unwrap().tools.root = std::env::temp_dir();
            assert!(capabilities(&router, "").await.1["draft_scope"].is_null());
            assert_eq!(submit(scope).await.unwrap().status(), StatusCode::CONFLICT);
            local_settings_guard(&state).unwrap().tools.root = root.0.clone();

            let retired = SurfaceFixture(root.0.with_extension("retired"));
            std::fs::rename(&root.0, &retired.0).unwrap();
            std::fs::create_dir(&root.0).unwrap();
            assert_eq!(submit(scope).await.unwrap().status(), StatusCode::CONFLICT);
            assert!(capabilities(&router, "").await.1["draft_scope"].is_null());
            assert_eq!(calls.load(Ordering::SeqCst), 0);
            assert_eq!(lock(&state.0.session.state).snapshot.revision, 0);
            std::fs::remove_dir(&root.0).unwrap();
            std::fs::rename(&retired.0, &root.0).unwrap();
            assert_eq!(submit(scope).await.unwrap().status(), StatusCode::ACCEPTED);
        }

        #[tokio::test]
        async fn legacy_and_scoped_http_reads_refuse_replacement_root_bytes() {
            let (router, _state, calls, root) = surface_app();
            let cookie = paired(&router).await;
            let (_, catalog) = capabilities(&router, &cookie).await;
            let caps = &catalog["capabilities"];
            let scope = caps["view_root"]["id"].as_str().unwrap();
            let retired = SurfaceFixture(root.0.with_extension("retired"));
            std::fs::rename(&root.0, &retired.0).unwrap();
            std::fs::create_dir(&root.0).unwrap();
            std::fs::write(root.0.join("sample.rs"), "REPLACEMENT").unwrap();
            for body in [
                serde_json::json!({"op":"file","path":"sample.rs"}),
                serde_json::json!({"op":"files"}),
                serde_json::json!({"op":"file_search","query":"sample"}),
                view(
                    caps,
                    scope,
                    serde_json::json!({"op":"file","path":"sample.rs"}),
                ),
            ] {
                let modern = body["op"] == "view";
                let (status, error) = reply(&router, &cookie, body).await;
                assert_eq!(status, StatusCode::FORBIDDEN);
                assert!(!error.to_string().contains("REPLACEMENT"));
                if modern {
                    assert_eq!(error["code"], "scope_denied");
                }
            }
            assert_eq!(calls.load(Ordering::SeqCst), 0);
        }

        #[tokio::test]
        async fn bounded_workers_and_revoked_queued_transport_admit_no_read() {
            let (router, state, calls, _root) = surface_app();
            let cookie = paired(&router).await;
            let (_, catalog) = capabilities(&router, &cookie).await;
            let caps = &catalog["capabilities"];
            let scope = caps["view_root"]["id"].as_str().unwrap();
            let body = view(
                caps,
                scope,
                serde_json::json!({"op":"file","path":"sample.rs"}),
            );
            let permits = (0..4)
                .map(|_| state.0.surface_slots.clone().try_acquire_owned().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(
                reply(&router, &cookie, body.clone()).await.0,
                StatusCode::TOO_MANY_REQUESTS
            );
            drop(permits);
            let host = state.0.surfaces.clone().unwrap();
            let actor = state.0.session.actor.as_str().to_owned();
            let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
            let (release_tx, release_rx) = std::sync::mpsc::channel();
            let blocker = tokio::task::spawn_blocking(move || {
                host.execute_if(&actor, aw_surfaces::Command::Capabilities, || {
                    let _ = entered_tx.send(());
                    release_rx.recv().unwrap();
                    true
                })
            });
            entered_rx.await.unwrap();
            let queued_router = router.clone();
            let queued_cookie = cookie.clone();
            let queued =
                tokio::spawn(async move { reply(&queued_router, &queued_cookie, body).await });
            while state.0.surface_slots.available_permits() == 4 {
                tokio::task::yield_now().await;
            }
            lock(&state.0.auth).cookie_hash = None;
            release_tx.send(()).unwrap();
            blocker.await.unwrap().unwrap();
            assert_eq!(queued.await.unwrap().0, StatusCode::UNAUTHORIZED);
            assert_eq!(calls.load(Ordering::SeqCst), 0);
        }

        #[tokio::test]
        async fn closed_surface_source_cannot_redisclose_capabilities() {
            let (router, state, calls, _root) = surface_app();
            let cookie = paired(&router).await;
            let (_, catalog) = capabilities(&router, &cookie).await;
            let caps = &catalog["capabilities"];
            let scope = caps["view_root"]["id"].as_str().unwrap();
            state.0.surfaces.as_ref().unwrap().shutdown();
            let (status, error) = reply(
                &router,
                &cookie,
                view(caps, scope, serde_json::json!({"op":"files"})),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN);
            assert_eq!(error["code"], "source_changed");
            let (status, catalog) = capabilities(&router, &cookie).await;
            assert_eq!(status, StatusCode::FORBIDDEN);
            assert!(catalog.get("capabilities").is_none());
            assert_eq!(calls.load(Ordering::SeqCst), 0);
        }

        #[tokio::test]
        async fn owner_snapshot_reads_only_the_committed_file_in_the_selected_scope() {
            let (router, _, calls, root) = file_owner();
            git(&root.0, &["init", "-b", "main"]);
            git(&root.0, &["config", "user.name", "Fixture"]);
            git(&root.0, &["config", "user.email", "f@example.invalid"]);
            git(&root.0, &["add", "sample.rs"]);
            git(&root.0, &["commit", "-m", "base"]);
            let base = git(&root.0, &["rev-parse", "HEAD"]);
            std::fs::write(root.0.join("sample.rs"), "second").unwrap();
            git(
                &root.0,
                &[
                    "commit",
                    "--author=Writer <writer@example.invalid>",
                    "--date=1700000000 -0330",
                    "-am",
                    "second",
                    "-m",
                    "Body <tag>",
                ],
            );
            std::fs::write(root.0.join("sample.rs"), "uncommitted").unwrap();
            let (_, catalog) = capabilities(&router, "").await;
            assert_eq!(catalog["git_snapshots"], true);
            let caps = &catalog["capabilities"];
            let scope = caps["view_root"]["id"].as_str().unwrap();
            let read = |scope: &str, request: serde_json::Value| {
                let body = serde_json::json!({"source_id":caps["source_id"],"scope_id":scope,"request":request});
                workspace_post(&router, "", "/api/workspace/git-snapshot", body)
            };
            let (status, opened) = read(scope, serde_json::json!({"op":"snapshot_head"})).await;
            assert_eq!(status, StatusCode::OK);
            let pin = &opened["result"];
            assert_eq!(pin["commit"], git(&root.0, &["rev-parse", "HEAD"]));
            let file = serde_json::json!({"op":"snapshot_blob","snapshot_id":pin["snapshot_id"],"path":"sample.rs"});
            assert_eq!(read("root", file.clone()).await.0, StatusCode::FORBIDDEN);
            let (status, blob) = read(scope, file).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(blob["result"]["text"], "second");
            assert_eq!(blob["result"]["commit"], pin["commit"]);
            let compare = |commit: &str| {
                serde_json::json!({"op":"snapshot_commit_blob",
                "snapshot_id":pin["snapshot_id"],"path":"sample.rs","commit":commit})
            };
            let (status, previous) = read(scope, compare(&base)).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(previous["result"]["snapshot_id"], pin["snapshot_id"]);
            assert_eq!(previous["result"]["text"], "<script>not HTML</script>\n");
            assert_eq!(previous["result"]["commit"], base);
            git(&root.0, &["commit", "-am", "later"]);
            let later = git(&root.0, &["rev-parse", "HEAD"]);
            assert_eq!(read(scope, compare(&later)).await.0, StatusCode::FORBIDDEN);
            assert_eq!(read(scope, compare(&base)).await.1, previous);
            std::fs::write(root.0.join("not-committed.rs"), "local").unwrap();
            let find = |query: &str| {
                serde_json::json!({"op":"snapshot_file_search",
                "snapshot_id":pin["snapshot_id"],"query":query,"page":0})
            };
            assert_eq!(read("root", find(".rs")).await.0, StatusCode::FORBIDDEN);
            assert_eq!(read(scope, find("")).await.0, StatusCode::BAD_REQUEST);
            let (status, found) = read(scope, find(".RS")).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(
                found["result"],
                serde_json::json!({"kind":"file_search",
                "snapshot_id":pin["snapshot_id"],"commit":pin["commit"],"query":".RS",
                "page":0,"paths":["sample.rs"],"more":false,"incomplete":false})
            );
            let commits = serde_json::json!({"op":"snapshot_commits","snapshot_id":pin["snapshot_id"],"page":0});
            assert_eq!(read("root", commits.clone()).await.0, StatusCode::FORBIDDEN);
            let (status, page) = read(scope, commits).await;
            assert_eq!(status, StatusCode::OK);
            let log = &page["result"];
            assert_eq!(log["commit"], pin["commit"]);
            assert_eq!(log["entries"].as_array().unwrap().len(), 2);
            assert_eq!(log["entries"][0]["commit"], pin["commit"]);
            assert_eq!(log["entries"][1]["commit"], base);
            assert_eq!(log["more"], false);
            let search = |query: &str| {
                serde_json::json!({"op":"snapshot_commits",
                "snapshot_id":pin["snapshot_id"],"page":0,"query":query})
            };
            assert_eq!(read("root", search("base")).await.0, StatusCode::FORBIDDEN);
            assert_eq!(read(scope, search("a\nb")).await.0, StatusCode::BAD_REQUEST);
            let (_, found) = read(scope, search("BASE")).await;
            assert_eq!(found["result"]["query"], "BASE");
            assert_eq!(found["result"]["commit"], pin["commit"]);
            assert_eq!(
                found["result"]["entries"],
                serde_json::json!([log["entries"][1]])
            );
            let (_, by_id) = read(scope, search(&base)).await;
            assert_eq!(by_id["result"]["entries"], found["result"]["entries"]);
            let (_, absent) = read(scope, search(&later)).await;
            assert_eq!(absent["result"]["entries"], serde_json::json!([]));
            let history = serde_json::json!({"op":"snapshot_history","snapshot_id":pin["snapshot_id"],"path":"sample.rs","page":0});
            assert_eq!(read("root", history.clone()).await.0, StatusCode::FORBIDDEN);
            let (status, rows) = read(scope, history).await;
            assert_eq!(status, StatusCode::OK);
            let history = &rows["result"];
            assert_eq!(history["commit"], pin["commit"]);
            assert_eq!(history["entries"][0]["commit"], pin["commit"]);
            assert_eq!(history["entries"][1]["commit"], base);
            assert_eq!(history["more"], false);
            let overview = |commit: &str| {
                serde_json::json!({"op":"snapshot_overview","snapshot_id":pin["snapshot_id"],
                    "page":0,"commit":commit})
            };
            let query = overview(pin["commit"].as_str().unwrap());
            assert_eq!(read("root", query.clone()).await.0, StatusCode::FORBIDDEN);
            assert_eq!(read(scope, overview(&later)).await.0, StatusCode::FORBIDDEN);
            let (status, listed) = read(scope, query).await;
            assert_eq!(status, StatusCode::OK);
            let files = &listed["result"];
            assert_eq!(files["parent"], base);
            assert_eq!(files["commit"], pin["commit"]);
            assert_eq!(
                files["details"]["author"],
                serde_json::json!({
                    "name":"Writer", "email":"writer@example.invalid", "timestamp":1700000000, "offset":"-0330"
                })
            );
            assert_eq!(files["details"]["committer"]["name"], "Fixture");
            assert_eq!(files["details"]["message"], "second\n\nBody <tag>\n");
            assert_eq!(
                files["entries"],
                serde_json::json!([{"path":"sample.rs","status":"M"}])
            );
            let change = |commit: &str| {
                serde_json::json!({"op":"snapshot_change","snapshot_id":pin["snapshot_id"],
                    "path":"sample.rs","commit":commit})
            };
            let selected = change(pin["commit"].as_str().unwrap());
            assert_eq!(
                read("root", selected.clone()).await.0,
                StatusCode::FORBIDDEN
            );
            assert_eq!(read(scope, change(&later)).await.0, StatusCode::FORBIDDEN);
            let (status, response) = read(scope, selected).await;
            assert_eq!(status, StatusCode::OK);
            let diff = &response["result"];
            assert_eq!(diff["parent"], base);
            assert_eq!(diff["commit"], pin["commit"]);
            assert_eq!(diff["before"]["text"], previous["result"]["text"]);
            assert_eq!(diff["after"]["text"], "second");
            // The new tip cannot be used through the old pin, but a second
            // authorized handle in this scope can supply it independently.
            let (_, newest) = read(scope, serde_json::json!({"op":"snapshot_head"})).await;
            let mut pair = overview(&base);
            pair["base"] = serde_json::json!({"snapshot_id":pin["snapshot_id"],"commit":later});
            assert_eq!(read(scope, pair.clone()).await.0, StatusCode::FORBIDDEN);
            pair["base"]["snapshot_id"] = newest["result"]["snapshot_id"].clone();
            let (status, page) = read(scope, pair.clone()).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(page["result"]["base"], pair["base"]);
            assert!(page["result"].get("parent").is_none());
            assert!(page["result"].get("details").is_none());
            assert_eq!(page["result"]["entries"], files["entries"]);
            let mut invalid = pair.clone();
            invalid["base"] = serde_json::Value::Null;
            assert_eq!(read(scope, invalid).await.0, StatusCode::BAD_REQUEST);
            let mut file = change(&base);
            file["base"] = pair["base"].clone();
            let (status, pair_diff) = read(scope, file.clone()).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(pair_diff["result"]["before"]["text"], "uncommitted");
            assert_eq!(pair_diff["result"]["after"], diff["before"]);
            file["base"]["commit"] = serde_json::json!(base);
            assert_eq!(read(scope, file).await.0, StatusCode::BAD_REQUEST);
            let (_, root) = read(scope, change(&base)).await;
            assert_eq!(root["result"]["before"], serde_json::Value::Null);
            assert_eq!(root["result"]["after"], diff["before"]);
            assert_eq!(calls.load(Ordering::SeqCst), 0);
        }

        #[tokio::test]
        async fn actual_http_worktrees_keep_samepath_reviews_and_indexes_independent() {
            let (router, state, calls, root) = surface_app();
            let cookie = paired(&router).await;
            git(&root.0, &["init", "-b", "main"]);
            git(&root.0, &["config", "user.name", "Fixture"]);
            git(
                &root.0,
                &["config", "user.email", "fixture@example.invalid"],
            );
            git(&root.0, &["add", "sample.rs"]);
            git(&root.0, &["commit", "-m", "fixture"]);
            let other = SurfaceFixture(root.0.with_extension("linked"));
            git(
                &root.0,
                &["worktree", "add", "-b", "other", other.0.to_str().unwrap()],
            );
            std::fs::write(root.0.join("sample.rs"), "only-A α\n").unwrap();
            std::fs::write(other.0.join("sample.rs"), "only-B 界\n").unwrap();
            let before = serde_json::to_value(&lock(&state.0.session.state).snapshot).unwrap();
            let index_a = git(
                &root.0,
                &["rev-parse", "--path-format=absolute", "--git-path", "index"],
            );
            let index_b = git(
                &other.0,
                &["rev-parse", "--path-format=absolute", "--git-path", "index"],
            );
            let indexes = (
                std::fs::read(&index_a).unwrap(),
                std::fs::read(&index_b).unwrap(),
            );
            let heads = (
                git(&root.0, &["rev-parse", "HEAD"]),
                git(&other.0, &["rev-parse", "HEAD"]),
            );
            let (_, catalog) = capabilities(&router, &cookie).await;
            let caps = &catalog["capabilities"];
            let scope = caps["view_root"]["id"].as_str().unwrap();
            let (status, inventory) = reply(
                &router,
                &cookie,
                view(
                    caps,
                    scope,
                    serde_json::json!({"op":"git_list","mode":"worktrees"}),
                ),
            )
            .await;
            assert_eq!(status, StatusCode::OK);
            let inventory = &inventory["result"];
            let item = inventory["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["path"].as_str() == other.0.to_str())
                .unwrap();
            let(status,opened)=reply(&router,&cookie,view(caps,scope,serde_json::json!({"op":"git_open","inventory_id":inventory["inventory_id"],"item_id":item["id"]}))).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(opened["scope_id"], scope);
            let other_scope = opened["result"]["context"]["id"].as_str().unwrap();
            let mut reviews = Vec::new();
            for current in [scope, other_scope] {
                let (status, changes) = reply(
                    &router,
                    &cookie,
                    view(
                        caps,
                        current,
                        serde_json::json!({"op":"git_list","mode":"changes"}),
                    ),
                )
                .await;
                assert_eq!(status, StatusCode::OK);
                let changes = &changes["result"];
                let(status,review)=reply(&router,&cookie,view(caps,current,serde_json::json!({"op":"git_open","inventory_id":changes["inventory_id"],"item_id":changes["items"][0]["id"]}))).await;
                assert_eq!(status, StatusCode::OK);
                reviews.push(review["result"].clone());
            }
            assert!(reviews[0].to_string().contains("only-A"));
            assert!(!reviews[0].to_string().contains("only-B"));
            assert!(reviews[1].to_string().contains("only-B"));
            assert!(!reviews[1].to_string().contains("only-A"));
            let (status, error) = reply(
                &router,
                &cookie,
                view(
                    caps,
                    other_scope,
                    serde_json::json!({"op":"file","path":"sample.rs"}),
                ),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN);
            assert_eq!(error["code"], "read_denied");
            assert_eq!(
                reply(
                    &router,
                    &cookie,
                    view(
                        caps,
                        scope,
                        serde_json::json!({"op":"file","path":"sample.rs"})
                    )
                )
                .await
                .0,
                StatusCode::OK
            );
            assert_eq!(
                serde_json::to_value(&lock(&state.0.session.state).snapshot).unwrap(),
                before
            );
            assert_eq!(
                indexes,
                (
                    std::fs::read(index_a).unwrap(),
                    std::fs::read(index_b).unwrap()
                )
            );
            assert_eq!(
                heads,
                (
                    git(&root.0, &["rev-parse", "HEAD"]),
                    git(&other.0, &["rev-parse", "HEAD"])
                )
            );
            assert_eq!(calls.load(Ordering::SeqCst), 0);
        }
    }
    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn surfaces_off_without_host_grant() {
        let (r, _, c) = app();
        let cookie = paired(&r).await;
        let response = r
            .clone()
            .oneshot(request(
                "GET",
                "/api/workspace",
                serde_json::Value::Null,
                Some(&cookie),
            ))
            .await
            .unwrap();
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()["enabled"],
            false
        );
        assert_eq!(
            r.oneshot(request(
                "POST",
                "/api/workspace/action",
                serde_json::json!({"op":"files"}),
                Some(&cookie)
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(c.load(Ordering::SeqCst), 0);
    }
    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn surfaces_require_authentication() {
        let (r, _, _, _root) = surface_app();
        for method in ["GET", "POST"] {
            let path = if method == "GET" {
                "/api/workspace"
            } else {
                "/api/workspace/action"
            };
            assert_eq!(
                r.clone()
                    .oneshot(request(
                        method,
                        path,
                        serde_json::json!({"op":"capabilities"}),
                        None
                    ))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::UNAUTHORIZED
            );
        }
    }
    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn surface_actor_is_taken_from_owner() {
        let (r, s, c, _root) = surface_app();
        let cookie = paired(&r).await;
        assert_eq!(
            r.oneshot(request(
                "POST",
                "/api/workspace/action",
                serde_json::json!({"op":"capabilities"}),
                Some(&cookie)
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::OK
        );
        assert!(s
            .0
            .surfaces
            .as_ref()
            .unwrap()
            .execute(
                "not-a-browser-supplied-actor",
                aw_surfaces::Command::Capabilities
            )
            .is_err());
        assert_eq!(c.load(Ordering::SeqCst), 0);
    }
    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn surface_file_read_is_not_a_model_call() {
        let (r, _, c, _root) = surface_app();
        let cookie = paired(&r).await;
        let response = r
            .oneshot(request(
                "POST",
                "/api/workspace/action",
                serde_json::json!({"op":"file","path":"sample.rs"}),
                Some(&cookie),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["text"], "<script>not HTML</script>\n");
        assert_eq!(c.load(Ordering::SeqCst), 0);
    }
    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn surface_files_are_from_fixed_root() {
        let (r, _, c, _root) = surface_app();
        let cookie = paired(&r).await;
        let response = r
            .oneshot(request(
                "POST",
                "/api/workspace/action",
                serde_json::json!({"op":"files","path":""}),
                Some(&cookie),
            ))
            .await
            .unwrap();
        let body = to_bytes(response.into_body(), 8192).await.unwrap();
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["entries"][0]["name"], "sample.rs");
        assert_eq!(c.load(Ordering::SeqCst), 0);
    }
    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn surface_rejects_forged_authority_fields() {
        for field in ["actor", "root", "endpoint", "api_key", "grant"] {
            let (r, _, _, _root) = surface_app();
            let cookie = paired(&r).await;
            let mut body = serde_json::json!({"op":"files","path":""});
            body[field] = serde_json::json!("forged");
            assert_eq!(
                r.oneshot(request(
                    "POST",
                    "/api/workspace/action",
                    body,
                    Some(&cookie)
                ))
                .await
                .unwrap()
                .status(),
                StatusCode::BAD_REQUEST
            );
        }
    }
    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn surface_cannot_be_generic_fetch_proxy() {
        let (r, _, _, _root) = surface_app();
        let cookie = paired(&r).await;
        assert_eq!(
            r.oneshot(request(
                "POST",
                "/api/workspace/action",
                serde_json::json!({"op":"fetch","url":"http://127.0.0.1/private"}),
                Some(&cookie)
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::BAD_REQUEST
        );
    }
    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn surface_shell_needs_owner_grant() {
        let (r, _, _, _root) = surface_app();
        let cookie = paired(&r).await;
        assert_eq!(r.oneshot(request("POST","/api/workspace/action",serde_json::json!({"op":"terminal_start","request_id":"one","context":"root","confirmed":true,"rows":24,"cols":80}),Some(&cookie))).await.unwrap().status(),StatusCode::FORBIDDEN);
    }
    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn surface_origin_boundary_is_unchanged() {
        let (r, _, _, _root) = surface_app();
        let cookie = paired(&r).await;
        let mut req = request(
            "POST",
            "/api/workspace/action",
            serde_json::json!({"op":"files"}),
            Some(&cookie),
        );
        req.headers_mut().insert(
            header::ORIGIN,
            HeaderValue::from_static("https://other.invalid"),
        );
        assert_eq!(
            r.oneshot(req).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
    }
    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn site_csp_only_adds_registered_origins() {
        let (r, _, _, _root) = surface_app();
        let response = r
            .oneshot(request("GET", "/", serde_json::Value::Null, None))
            .await
            .unwrap();
        let csp = response.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        assert!(csp.contains("frame-src https://docs.example.test"));
        assert!(csp.contains("frame-ancestors 'none'"));
        assert!(csp.contains("connect-src 'self'"));
        assert!(!csp.contains("script-src *"));
    }
    #[tokio::test]
    async fn disabled_workspace_csp_keeps_default() {
        let (r, _, _) = app();
        let response = r
            .oneshot(request("GET", "/app.js", serde_json::Value::Null, None))
            .await
            .unwrap();
        assert_eq!(response.headers()[header::CONTENT_SECURITY_POLICY], CSP);
    }
    #[tokio::test]
    async fn html_style_nonce_is_fresh_response_local_and_does_not_enable_scripts_or_attributes() {
        let (router, _, calls) = app();
        let mut previous: Option<String> = None;
        for _ in 0..2 {
            let response = router
                .clone()
                .oneshot(request("GET", "/", serde_json::Value::Null, None))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            let csp = response.headers()[header::CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap()
                .to_owned();
            let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
            let html = String::from_utf8(body.to_vec()).unwrap();
            let nonce = html
                .split_once("name=\"aw-style-nonce\" content=\"")
                .unwrap()
                .1
                .split_once('"')
                .unwrap()
                .0;
            assert!(valid_token(nonce));
            assert!(!html.contains(STYLE_NONCE_PLACEHOLDER));
            assert_eq!(csp.replace(&format!(" 'nonce-{nonce}'"), ""), CSP);
            assert!(csp.contains("script-src 'self';"));
            assert!(!csp.contains("'unsafe-inline'"));
            if let Some(previous) = &previous {
                assert_ne!(nonce, previous.as_str());
            }
            previous = Some(nonce.to_owned());
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn surfaces_do_not_survive_logout_authority() {
        let (r, s, _, _root) = surface_app();
        let cookie = paired(&r).await;
        let host = s.0.surfaces.clone().unwrap();
        assert_eq!(
            r.oneshot(request(
                "POST",
                "/api/logout",
                serde_json::json!({}),
                Some(&cookie)
            ))
            .await
            .unwrap()
            .status(),
            StatusCode::OK
        );
        assert!(host
            .execute(s.0.session.actor.as_str(), aw_surfaces::Command::Terminals)
            .is_err());
    }
    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn observed_surface_never_changes_agent_configuration() {
        let (r, s, c, _root) = surface_app();
        let cookie = paired(&r).await;
        let before = lock(&s.0.session.state).snapshot.identity.clone();
        r.oneshot(request(
            "POST",
            "/api/workspace/action",
            serde_json::json!({"op":"files","path":""}),
            Some(&cookie),
        ))
        .await
        .unwrap();
        assert_eq!(
            serde_json::to_value(before).unwrap(),
            serde_json::to_value(lock(&s.0.session.state).snapshot.identity.clone()).unwrap()
        );
        assert_eq!(c.load(Ordering::SeqCst), 0);
    }
    #[tokio::test]
    async fn theme_bootstrap_assets_are_same_origin_and_strict_csp_safe() {
        let (router, _, calls) = app();
        for (path, content_type, marker) in [
            (
                "/theme-bootstrap.js",
                "text/javascript; charset=utf-8",
                "__awThemeReady",
            ),
            (
                "/theme-bootstrap.css",
                "text/css; charset=utf-8",
                "#aw-boot",
            ),
        ] {
            let response = router
                .clone()
                .oneshot(request("GET", path, serde_json::Value::Null, None))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(response.headers()[header::CONTENT_TYPE], content_type);
            assert_eq!(response.headers()[header::CONTENT_SECURITY_POLICY], CSP);
            let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
            assert!(String::from_utf8_lossy(&body).contains(marker));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn embedded_browser_shell_is_solid_abird_and_workspace_first() {
        let app = include_str!("../web/src/main.jsx");
        let styles = include_str!("../web/src/styles.css");
        let package = include_str!("../web/package.json");
        let built = include_str!("../web/dist/index.html");
        assert!(package.contains("solid-js"));
        assert!(app.contains("SessionNavigator"));
        assert!(app.contains("GitNavigator"));
        assert!(app.contains("FilesNavigator"));
        assert!(app.contains("ChatGPT subscription"));
        assert!(app.contains("openai-responses"));
        assert!(app.contains("Saved profiles & provider presets"));
        assert!(app.contains("Add another connection"));
        assert!(app.contains("Presentation"));
        assert!(app.contains("Status rows"));
        assert!(app.contains("status_lines"));
        assert!(app.contains("Save presentation"));
        assert!(app.contains("uiDraft().show_performance"));
        assert!(styles.contains("--sidebar-width: 260px"));
        assert!(app.contains(r#"localStorage.getItem("aw.sidebar.width")) || 260"#));
        assert!(styles.contains("--green: #72bd8c"));
        assert!(styles.contains(".workspace-chrome"));
        assert!(styles.contains(".command-palette"));
        assert!(styles.contains(".document-tabs"));
        assert!(styles.contains(".sidebar-resizer"));
        assert!(styles.contains(".navigator-search"));
        assert!(styles.contains(".composer-dock"));
        assert!(styles.contains(".provider-grid"));
        assert!(app.contains("CodeFile"));
        assert!(app.contains("CodeDiff"));
        assert!(app.contains("file_search"));
        assert!(built.contains("/theme-bootstrap.css"));
        assert!(built.contains("/theme-bootstrap.js"));
        assert!(built.contains("/app.js"));
        assert!(built.contains("/style.css"));
        assert!(built.find("/theme-bootstrap.css") < built.find("/theme-bootstrap.js"));
        assert!(built.find("/theme-bootstrap.js") < built.find("/app.js"));
        assert!(!built.contains("<style"));
        assert!(built.match_indices("<script").all(|(at, _)| {
            built[at..]
                .split_once('>')
                .is_some_and(|(tag, _)| tag.contains(" src="))
        }));
        assert!(!built.contains("node_modules"));
        let editor_source = include_str!("../web/src/code-surface.jsx");
        assert!(editor_source.contains("MergeView"));
        assert!(editor_source.contains("github-dark-default"));
        let editor = include_str!("../web/dist/chunk-code-surface.js");
        assert!(editor.len() > 100_000);
        assert!(editor.contains("github-dark-default"));
    }

    #[cfg(feature = "surfaces")]
    #[tokio::test]
    async fn surface_static_assets_are_embedded_without_secrets() {
        let (r, _, _, _root) = surface_app();
        for path in [
            "/workspace.js",
            "/workspace-sidebars.js",
            "/workspace-model.js",
            "/workspace.css",
            "/settings.js",
        ] {
            let response = r
                .clone()
                .oneshot(request("GET", path, serde_json::Value::Null, None))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let body = to_bytes(response.into_body(), 200_000).await.unwrap();
            assert!(!String::from_utf8_lossy(&body).contains(CODE));
        }
    }
}
