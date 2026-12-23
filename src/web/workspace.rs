//! Thin authenticated HTTP adapter for the blocking, UI-independent surface host.
//! No caller-selected roots, shell programs, grants, credentials or fetch proxy.
use super::*;
use aw_surfaces::{Command, Error as SurfaceError};

#[cfg(target_os = "linux")]
pub(super) mod files;

type Identity = Option<(String, String)>;
pub(super) struct WorkspaceError {
    error: ApiError,
    code: &'static str,
    identity: Identity,
}
impl IntoResponse for WorkspaceError {
    fn into_response(self) -> Response {
        if let Some((source, scope)) = self.identity {
            (self.error.0, Json(serde_json::json!({"error":self.error.1,"code":self.code,"source_id":source,"scope_id":scope}))).into_response()
        } else {
            self.error.into_response()
        }
    }
}
fn failure(error: SurfaceError, identity: Identity) -> WorkspaceError {
    let (status, message, code) = match error {
        SurfaceError::SourceChanged => (
            StatusCode::FORBIDDEN,
            "workspace source changed; refresh capabilities",
            "source_changed",
        ),
        SurfaceError::ScopeChanged(s) => (StatusCode::FORBIDDEN, s, "scope_denied"),
        SurfaceError::Denied(s) => (StatusCode::FORBIDDEN, s, "read_denied"),
        SurfaceError::Invalid(s) => (StatusCode::BAD_REQUEST, s, "invalid_request"),
        SurfaceError::Conflict(s) => (StatusCode::CONFLICT, s, "refresh_required"),
        SurfaceError::Limit(s) => (StatusCode::PAYLOAD_TOO_LARGE, s, "view_limit"),
        SurfaceError::Unavailable(s) => (StatusCode::SERVICE_UNAVAILABLE, s, "unavailable"),
    };
    WorkspaceError {
        error: ApiError(status, message),
        code,
        identity,
    }
}
fn plain(error: ApiError, identity: Identity) -> WorkspaceError {
    WorkspaceError {
        error,
        code: "request_failed",
        identity,
    }
}
fn view_identity(command: &Command) -> Identity {
    fn bounded(id: &str) -> bool {
        !id.is_empty()
            && id.len() <= 128
            && id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    }
    match command {
        Command::View {
            source_id,
            scope_id,
            ..
        } if bounded(source_id) && bounded(scope_id) => Some((source_id.clone(), scope_id.clone())),
        _ => None,
    }
}

fn remote_targets(app: &AppState) -> serde_json::Value {
    serde_json::json!(app
        .0
        .remote_workspace_router
        .as_ref()
        .map(|router| router.descriptors())
        .unwrap_or_default())
}

fn remote_failure(error: RemoteWorkspaceTargetError, identity: Identity) -> WorkspaceError {
    let (status, code) = match error.code {
        RemoteWorkspaceTargetErrorCode::SourceChanged => (StatusCode::FORBIDDEN, "source_changed"),
        RemoteWorkspaceTargetErrorCode::ScopeChanged => (StatusCode::FORBIDDEN, "scope_denied"),
        RemoteWorkspaceTargetErrorCode::Denied => (StatusCode::FORBIDDEN, "read_denied"),
        RemoteWorkspaceTargetErrorCode::Invalid => (StatusCode::BAD_REQUEST, "invalid_request"),
        RemoteWorkspaceTargetErrorCode::Conflict => (StatusCode::CONFLICT, "refresh_required"),
        RemoteWorkspaceTargetErrorCode::Limit => (StatusCode::PAYLOAD_TOO_LARGE, "view_limit"),
        RemoteWorkspaceTargetErrorCode::Unavailable => {
            (StatusCode::SERVICE_UNAVAILABLE, "unavailable")
        }
    };
    WorkspaceError {
        error: ApiError(status, error.message),
        code,
        identity: error.source_id.zip(error.scope_id).or(identity),
    }
}

pub(super) async fn capabilities(Extension(app): Extension<AppState>) -> ApiResult<Response> {
    if !auth_alive(&app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "session expired"));
    }
    let Some(host) = app.0.surfaces.clone() else {
        return Ok(Json(serde_json::json!({
            "enabled":false,
            "instance":lock(&app.0.session.state).snapshot.instance,
            "targets":remote_targets(&app),
            "hint":"start the owner with --web-workspace to grant human Files/Git views"
        }))
        .into_response());
    };
    execute_with_host(&app, host, Command::Capabilities, true)
        .await
        .map_err(|error| error.error)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RemoteTargetRequest {
    target_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RemoteTargetActionRequest {
    target_id: String,
    command: Command,
}

pub(super) async fn remote_capabilities(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<
        Json<RemoteTargetRequest>,
        axum::extract::rejection::JsonRejection,
    >,
) -> std::result::Result<Response, WorkspaceError> {
    let Json(payload) = payload.map_err(|_| {
        plain(
            ApiError(
                StatusCode::BAD_REQUEST,
                "invalid remote Workspace target request",
            ),
            None,
        )
    })?;
    execute_remote_target(&app, payload.target_id, None).await
}

pub(super) async fn remote_action(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<
        Json<RemoteTargetActionRequest>,
        axum::extract::rejection::JsonRejection,
    >,
) -> std::result::Result<Response, WorkspaceError> {
    let Json(payload) = payload.map_err(|_| {
        plain(
            ApiError(
                StatusCode::BAD_REQUEST,
                "invalid remote Workspace action request",
            ),
            None,
        )
    })?;
    let identity = view_identity(&payload.command);
    if !matches!(payload.command, Command::View { .. }) {
        return Err(plain(
            ApiError(
                StatusCode::FORBIDDEN,
                "remote Workspace target accepts read-only View commands only",
            ),
            identity,
        ));
    }
    execute_remote_target(&app, payload.target_id, Some(payload.command)).await
}

pub(super) async fn action(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<Command>, axum::extract::rejection::JsonRejection>,
) -> std::result::Result<Response, WorkspaceError> {
    let Json(command) = payload.map_err(|_| {
        plain(
            ApiError(StatusCode::BAD_REQUEST, "invalid typed workspace command"),
            None,
        )
    })?;
    let identity = view_identity(&command);
    let host = app.0.surfaces.clone().ok_or_else(|| {
        plain(
            ApiError(
                StatusCode::FORBIDDEN,
                "workspace services were not enabled by the owner",
            ),
            identity,
        )
    })?;
    execute_with_host(&app, host, command, false).await
}

async fn execute_remote_target(
    app: &AppState,
    target_id: String,
    command: Option<Command>,
) -> std::result::Result<Response, WorkspaceError> {
    if !auth_alive(app) {
        return Err(plain(
            ApiError(StatusCode::UNAUTHORIZED, "session expired"),
            command.as_ref().and_then(view_identity),
        ));
    }
    let router = app.0.remote_workspace_router.clone().ok_or_else(|| {
        plain(
            ApiError(
                StatusCode::FORBIDDEN,
                "remote Workspace targets were not admitted by the owner",
            ),
            command.as_ref().and_then(view_identity),
        )
    })?;
    let permit = app
        .0
        .surface_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| {
            plain(
                ApiError(
                    StatusCode::TOO_MANY_REQUESTS,
                    "workspace workers busy; no action admitted",
                ),
                command.as_ref().and_then(view_identity),
            )
        })?;
    let executing = app.clone();
    let identity = command.as_ref().and_then(view_identity);
    let worker_identity = identity.clone();
    let target = target_id.clone();
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        if !auth_alive(&executing) {
            return Err(plain(
                ApiError(StatusCode::UNAUTHORIZED, "session expired"),
                worker_identity.clone(),
            ));
        }
        let result = match command {
            Some(command) => router.execute(&target, command),
            None => router.capabilities(&target),
        };
        if !auth_alive(&executing) {
            return Err(plain(
                ApiError(
                    StatusCode::UNAUTHORIZED,
                    "session expired before remote view disclosure",
                ),
                worker_identity.clone(),
            ));
        }
        result
            .map(Json)
            .map(|value| value.into_response())
            .map_err(|error| remote_failure(error, worker_identity))
    })
    .await
    .map_err(|_| {
        plain(
            ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                "remote Workspace worker failed",
            ),
            identity,
        )
    })?;
    result
}

pub(super) async fn capabilities_with_host(
    app: &AppState,
    host: Arc<aw_surfaces::SurfaceHost>,
) -> Response {
    match execute_with_host(app, host, Command::Capabilities, true).await {
        Ok(response) => response,
        Err(error) => error.into_response(),
    }
}

pub(super) async fn action_with_host(
    app: &AppState,
    host: Arc<aw_surfaces::SurfaceHost>,
    command: Command,
) -> Response {
    match execute_with_host(app, host, command, false).await {
        Ok(response) => response,
        Err(error) => error.into_response(),
    }
}

// A view label is not a working directory. Only confirm an existing local
// execution binding; never derive a new one from a view or a browser path.
fn owner_scope<'a>(app: &AppState, host: &'a Arc<aw_surfaces::SurfaceHost>) -> Option<&'a str> {
    if app.0.owned_sessions_only || !Arc::ptr_eq(app.0.surfaces.as_ref()?, host) {
        return None;
    }
    let root = {
        let settings = local_settings_guard(app).ok()?;
        if settings.context.working_directory != host.root()
            || settings.tools.execution_site != "local"
        {
            return None;
        }
        settings.tools.root.clone()
    };
    if root.canonicalize().ok()? != host.root() {
        return None;
    }
    if let Some(session) = lock(&app.0.session.persistence).as_ref() {
        if session.allow_transfer
            || session.actor != app.0.session.actor
            || session.binding.working_directory != host.root()
            || session.binding.tool_root != host.root()
        {
            return None;
        }
    }
    let scope = host.current_root_scope()?;
    let snapshot = &lock(&app.0.session.state).snapshot;
    (snapshot.tool_host == "local" && !snapshot.saved.as_ref().is_some_and(|s| s.imported))
        .then_some(scope)
}

fn draft_scope<'a>(app: &AppState, host: &'a Arc<aw_surfaces::SurfaceHost>) -> Option<&'a str> {
    let scope = owner_scope(app, host)?;
    let snapshot = &lock(&app.0.session.state).snapshot;
    (snapshot.saved.is_none()
        && snapshot.turns.is_empty()
        && snapshot.context_blocks.is_empty()
        && !snapshot.context_checkpoint
        && !snapshot.needs_reconciliation
        && !snapshot.busy
        && snapshot.pending.is_none())
    .then_some(scope)
}

/// Exact byte range in the original UTF-8 file. The browser supplies the
/// reviewed prompt itself; the server never appends bytes from a path.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReviewedFile {
    source_id: String,
    scope_id: String,
    path: String,
    sha256: String,
    start: usize,
    end: usize,
}

fn file_version(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn surface_slot(app: &AppState) -> ApiResult<tokio::sync::OwnedSemaphorePermit> {
    app.0
        .surface_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| {
            ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "workspace workers busy; no action admitted",
            )
        })
}

pub(super) async fn check_prompt_scope(
    app: &AppState,
    command: &PromptCommand,
    has_options: bool,
) -> ApiResult<()> {
    let changed = ApiError(
        StatusCode::CONFLICT,
        "File or destination changed. Review the file again before sending.",
    );
    let review = if let Some(file) = &command.reviewed_file {
        if command.account_id.is_none()
            || command.retry_operation_id.is_some()
            || has_options
            || command.prompt.len() > aw_agent_kernel::message::MAX_PAYLOAD_BYTES
            || command.prompt.contains('\0')
            || file.path.len() > 4096
            || file.source_id.len() > 128
            || file.scope_id.len() > 128
            || file.sha256.len() != 64
            || file.start >= file.end
            || file.end - file.start > command.prompt.len()
        {
            return Err(ApiError(StatusCode::BAD_REQUEST, "invalid file question"));
        }
        let suffix = command.prompt.len() - (file.end - file.start);
        Some((file.clone(), command.prompt.as_bytes()[suffix..].to_vec()))
    } else {
        None
    };
    let permit = surface_slot(app)?;
    let owner = app.clone();
    let first = command.expected_draft_scope.is_some();
    let current = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let host = owner.0.surfaces.as_ref()?;
        let scope = if first {
            draft_scope(&owner, host)?
        } else {
            owner_scope(&owner, host)?
        };
        if let Some((file, sent)) = review {
            if scope != file.scope_id {
                return None;
            }
            let read = Command::View {
                source_id: file.source_id,
                scope_id: file.scope_id,
                request: aw_surfaces::ViewRequest::File { path: file.path },
            };
            let value = host
                .execute_if(owner.0.session.actor.as_str(), read, || auth_alive(&owner))
                .ok()?;
            let text = value["result"]["text"].as_str()?;
            if file_version(text) != file.sha256
                || text.get(file.start..file.end)?.as_bytes() != sent
            {
                return None;
            }
        }
        Some(scope.to_owned())
    })
    .await
    .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "workspace worker failed"))?;
    if !auth_alive(app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "session expired"));
    }
    if current.is_none() && command.reviewed_file.is_some() {
        return Err(changed);
    }
    if first && current != command.expected_draft_scope {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Draft folder changed or unavailable. Review the destination in Files before sending.",
        ));
    }
    Ok(())
}

fn snapshot_owner(app: &AppState, host: &Arc<aw_surfaces::SurfaceHost>) -> bool {
    !app.0.owned_sessions_only
        && require_owner_settings(app).is_ok()
        && app
            .0
            .surfaces
            .as_ref()
            .is_some_and(|local| Arc::ptr_eq(host, local))
}

pub(super) async fn git_snapshot(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<
        Json<aw_surfaces::GitSnapshotRead>,
        axum::extract::rejection::JsonRejection,
    >,
) -> std::result::Result<Response, WorkspaceError> {
    let Json(read) = payload.map_err(|_| {
        plain(
            ApiError(StatusCode::BAD_REQUEST, "invalid Git snapshot request"),
            None,
        )
    })?;
    let host = app
        .0
        .surfaces
        .clone()
        .filter(|host| snapshot_owner(&app, host))
        .ok_or_else(|| {
            plain(
                ApiError(
                    StatusCode::FORBIDDEN,
                    "Git snapshots require the local workspace owner",
                ),
                None,
            )
        })?;
    let identity = (surface_read::bounded_id(&read.source_id)
        && surface_read::bounded_id(&read.scope_id))
    .then(|| (read.source_id.clone(), read.scope_id.clone()));
    execute_local(
        &app,
        host,
        identity,
        false,
        false,
        move |host, actor, app| host.git_snapshot_if(actor, read, || auth_alive(app)),
    )
    .await
}

async fn execute_with_host(
    app: &AppState,
    host: Arc<aw_surfaces::SurfaceHost>,
    command: Command,
    capabilities: bool,
) -> std::result::Result<Response, WorkspaceError> {
    let identity = view_identity(&command);
    let file_read = matches!(
        &command,
        Command::View {
            request: aw_surfaces::ViewRequest::File { .. },
            ..
        }
    );
    execute_local(
        app,
        host,
        identity,
        capabilities,
        file_read,
        move |host, actor, app| host.execute_if(actor, command, || auth_alive(app)),
    )
    .await
}

async fn execute_local(
    app: &AppState,
    host: Arc<aw_surfaces::SurfaceHost>,
    identity: Identity,
    capabilities: bool,
    file_read: bool,
    execute: impl FnOnce(&aw_surfaces::SurfaceHost, &str, &AppState) -> aw_surfaces::Result<serde_json::Value>
        + Send
        + 'static,
) -> std::result::Result<Response, WorkspaceError> {
    let permit = surface_slot(app).map_err(|error| plain(error, identity.clone()))?;
    let actor = app.0.session.actor.as_str().to_string();
    let executing = app.clone();
    let worker_identity = identity.clone();
    let body = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        if !auth_alive(&executing) {
            return Err(plain(
                ApiError(StatusCode::UNAUTHORIZED, "session expired"),
                worker_identity,
            ));
        }
        let result = execute(&host, &actor, &executing);
        if !auth_alive(&executing) {
            return Err(plain(
                ApiError(
                    StatusCode::UNAUTHORIZED,
                    "session expired before view disclosure",
                ),
                worker_identity,
            ));
        }
        let mut result = result.map_err(|error| failure(error, worker_identity.clone()))?;
        if file_read && owner_scope(&executing, &host).is_some() {
            if let Some(text) = result["result"]["text"].as_str() {
                result["result"]["file_sha256"] = file_version(text).into();
            }
        }
        let value = if capabilities {
            let draft_scope = draft_scope(&executing, &host);
            serde_json::json!({
                "draft_scope":draft_scope,
                "git_snapshots":snapshot_owner(&executing, &host),
                "file_activity":cfg!(target_os = "linux") && owner_scope(&executing, &host).is_some(),
                "enabled":true,
                "instance":lock(&executing.0.session.state).snapshot.instance,
                "capabilities":result,
                "targets":remote_targets(&executing)
            })
        } else {
            result
        };
        let body = serde_json::to_vec(&value).map_err(|_| {
            plain(
                ApiError(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "workspace response encoding failed",
                ),
                worker_identity.clone(),
            )
        })?;
        if !auth_alive(&executing) {
            return Err(plain(
                ApiError(
                    StatusCode::UNAUTHORIZED,
                    "session expired before view disclosure",
                ),
                worker_identity,
            ));
        }
        Ok(body)
    })
    .await
    .map_err(|_| {
        plain(
            ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                "workspace worker failed; inspect owner before retry",
            ),
            identity.clone(),
        )
    })??;
    if !auth_alive(app) {
        return Err(plain(
            ApiError(
                StatusCode::UNAUTHORIZED,
                "session expired before view disclosure",
            ),
            identity,
        ));
    }
    Ok((
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body,
    )
        .into_response())
}

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../web/workspace.js"),
    )
}
pub(super) async fn model() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../web/workspace-model.js"),
    )
}
pub(super) async fn styles() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../../web/workspace.css"),
    )
}
