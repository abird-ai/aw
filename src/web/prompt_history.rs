//! Explicit private search over the current saved conversation. Return only
//! positions into that projection, not prompt bodies, actor IDs or tag lists.
use super::*;
use crate::prompts::Prompts;
use aw_client::protocol::PromptHistoryQuery as Query;

#[derive(Serialize)]
pub(super) struct Page {
    matches: Vec<Position>,
    more: bool,
}

#[derive(Serialize)]
struct Position {
    turn_index: usize,
    message_index: usize,
    origin: &'static str,
}

pub(super) async fn read(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<Query>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Json<Page>> {
    if !prompt_input::private_browser(&app) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "private browser owner required",
        ));
    }
    let Json(query) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid prompt search"))?;
    Ok(Json(search(&app, query).await?))
}

#[cfg(target_os = "linux")]
pub(super) fn native_available(app: &AppState) -> bool {
    matches!(app.1, Authority::Local(_))
        && auth_alive(app)
        && !app.0.owned_sessions_only
        && app.0.session.store.is_some()
}

#[cfg(target_os = "linux")]
pub(super) async fn native(app: &AppState, query: Query) -> ApiResult<Page> {
    if !native_available(app) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "private local owner required",
        ));
    }
    search(app, query).await
}

async fn search(app: &AppState, query: Query) -> ApiResult<Page> {
    let filter = Prompts::parse(&query.filter)
        .ok_or(ApiError(StatusCode::BAD_REQUEST, "invalid prompt filter"))?;
    query
        .validate_search()
        .map_err(|message| ApiError(StatusCode::BAD_REQUEST, message))?;
    let _admission = app
        .0
        .session
        .admission
        .try_lock()
        .map_err(|_| ApiError(StatusCode::CONFLICT, "session busy; refresh"))?;
    let revision = query.expected_revision;
    idle_revision(app, revision)?;
    let p = current_persistence(app)?;
    let saved = {
        let state = lock(&app.0.session.state);
        state
            .snapshot
            .saved
            .as_ref()
            .filter(|s| {
                state.snapshot.instance == query.expected_instance
                    && s.session_id == query.session_id
                    && s.branch_id == query.branch_id
                    && p.handle.session_id() == s.session_id
                    && p.actor == app.0.session.actor
            })
            .cloned()
            .ok_or(ApiError(
                StatusCode::CONFLICT,
                "saved conversation changed; refresh",
            ))?
    };
    let session = app.0.session.clone();
    let page = store_work(move || {
        let (history, sources) = p.handle.read_owned_input_history()?;
        let branch = p.handle.branch()?;
        if branch.head != saved.head
            || branch.revision != saved.branch_revision
            || branch.id != saved.branch_id
        {
            return Err(Error::Conflict("saved conversation changed; refresh"));
        }
        // A failed settlement can refresh the saved head without publishing
        // its Turn. Never return positions from a different transcript.
        {
            let state = lock(&session.state);
            let displayed = &state.snapshot.turns;
            if history.turns.len() != displayed.len()
                || !history
                    .turns
                    .iter()
                    .zip(displayed)
                    .all(|(a, b)| a.same_inputs(b))
            {
                return Err(Error::Conflict("displayed conversation changed; refresh"));
            }
        }
        let (inputs, more) =
            filter.recent(&sources, &history.turns, p.actor.as_str(), &query.search);
        let matches = inputs
            .into_iter()
            .map(|item| Position {
                turn_index: item.turn_index,
                message_index: item.index,
                origin: item.source.origin().as_str(),
            })
            .collect();
        Ok(Page { matches, more })
    })
    .await?;
    if !auth_alive(app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "session expired"));
    }
    idle_revision(app, revision)?;
    Ok(page)
}
