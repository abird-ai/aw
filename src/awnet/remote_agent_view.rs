//! Protected Agent discovery/history: authenticated device principal, never service owner.
use super::services::{
    AgentPromptHistoryQuery, MachineReadRequest, MachineReadResponse,
    RemoteWorkspaceErrorCode as Code, RemoteWorkspaceProjection,
    RemoteWorkspaceProjectionError as ProjectionError, RemoteWorkspaceRequest,
    RemoteWorkspaceResponse, RemoteWorkspaceViewRequest,
};
use aw::{prompts::Prompts, Error, PrincipalId};
use aw_store::{
    AuthenticatedStableUser, RemoteViewPermission, SessionStore, SessionView, WorkspaceAgentTarget,
    MAX_WORKSPACE_AGENT_TURNS,
};
use serde::Serialize;
use serde_json::{json, Value};

const MAX_AGENT_VIEW_BYTES: usize = 2 * 1024 * 1024;

#[derive(Serialize)]
struct VisibleTurn {
    id: u64,
    prompt: String,
    answer: String,
    outcome: aw::conversation::Outcome,
}

fn error(code: Code, message: &'static str) -> ProjectionError {
    ProjectionError { code, message }
}

fn store_error(error: Error) -> ProjectionError {
    let (code, message) = match error {
        Error::Denied(_) => (Code::Denied, "remote Agent view denied"),
        Error::Conflict(_) => (
            Code::Conflict,
            "remote Agent snapshot changed or owner active",
        ),
        Error::Limit(_) => (
            Code::Limit,
            "remote Agent view exceeds bounded history limit",
        ),
        _ => (Code::Unavailable, "remote Agent view unavailable"),
    };
    ProjectionError { code, message }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn project(
    store: &SessionStore,
    actor: &PrincipalId,
    workspace_id: &str,
    request: &RemoteWorkspaceViewRequest,
) -> Result<Value, ProjectionError> {
    let store_id = store.store_id().map_err(store_error)?;
    let value = match request {
        RemoteWorkspaceViewRequest::Agents => {
            let mut targets = store
                .workspace_agent_targets(actor, workspace_id)
                .map_err(store_error)?;
            for target in &mut targets {
                target.title = aw::presentation::safe_text(&target.title);
                target.branch_name = aw::presentation::safe_text(&target.branch_name);
            }
            json!({"kind":"agents","store_id":store_id,"targets":targets,"bounded_recent":true,"read_only":true})
        }
        RemoteWorkspaceViewRequest::Agent {
            store_id: requested_store,
            session_id,
            branch_id,
        } => {
            if requested_store != &store_id || !valid_id(session_id) || !valid_id(branch_id) {
                return Err(error(Code::Denied, "remote Agent target unavailable"));
            }
            let view = store
                .read_workspace_agent_view(actor, workspace_id, session_id, branch_id)
                .map_err(store_error)?;
            return agent_snapshot(&store_id, &view, None);
        }
        RemoteWorkspaceViewRequest::AgentPromptHistory(query) => {
            if query.store_id != store_id {
                return Err(error(Code::Denied, "remote Agent target unavailable"));
            }
            let filter = query.prompt_filter()?;
            let (view, positions) = store
                .read_workspace_agent_prompt_matches(
                    actor,
                    workspace_id,
                    &query.session_id,
                    &query.branch_id,
                    (&query.head, query.revision),
                    filter.view(actor.as_str()),
                )
                .map_err(store_error)?;
            return agent_snapshot(&store_id, &view, Some((query, positions)));
        }
        _ => {
            return Err(error(
                Code::Denied,
                "remote Agent reader does not permit this surface",
            ))
        }
    };
    bounded(value)
}

fn bounded(value: Value) -> Result<Value, ProjectionError> {
    if serde_json::to_vec(&value)
        .map_err(|_| error(Code::Unavailable, "remote Agent projection unavailable"))?
        .len()
        > MAX_AGENT_VIEW_BYTES
    {
        return Err(error(
            Code::Limit,
            "remote Agent view exceeds bounded history limit",
        ));
    }
    Ok(value)
}

impl AgentPromptHistoryQuery {
    pub(super) fn prompt_filter(&self) -> Result<Prompts, ProjectionError> {
        let invalid = || error(Code::Invalid, "invalid remote prompt query");
        if !valid_id(&self.store_id)
            || !valid_id(&self.session_id)
            || !valid_id(&self.branch_id)
            || !valid_id(&self.head)
            || self.turn_ids.len() > MAX_WORKSPACE_AGENT_TURNS
            || self.search.chars().count() > 1024
            || self.filter.contains(char::is_whitespace)
        {
            return Err(invalid());
        }
        Prompts::query(&self.filter)
            .map(|(filter, _)| filter)
            .map_err(|_| invalid())
    }

    fn result(&self, turn_indices: &[usize]) -> Value {
        json!({
            "kind":"agent_prompt_history", "read_only":true,
            "store_id":self.store_id, "session_id":self.session_id, "branch_id":self.branch_id,
            "head":self.head, "revision":self.revision, "turn_indices":turn_indices
        })
    }
}

/// A filter must not turn an oversized, omitted or hidden input into a search
/// oracle. Use precisely the Agent reader's displayed text and byte limit.
fn agent_snapshot(
    store_id: &str,
    view: &SessionView,
    private: Option<(&AgentPromptHistoryQuery, Vec<usize>)>,
) -> Result<Value, ProjectionError> {
    let omitted_turns = view
        .history
        .turns
        .len()
        .saturating_sub(MAX_WORKSPACE_AGENT_TURNS);
    // Never serialize a raw Turn, context, ToolRecord, receipt or principal.
    let turns = view.history.turns[omitted_turns..]
        .iter()
        .map(|turn| VisibleTurn {
            id: turn.id,
            prompt: aw::presentation::safe_text(&turn.prompt),
            answer: aw::presentation::safe_text(&turn.answer),
            outcome: turn.outcome,
        })
        .collect::<Vec<_>>();
    let snapshot = bounded(json!({
        "kind":"agent","store_id":store_id,"session_id":view.session.id,"branch_id":view.branch.id,
        "title":aw::presentation::safe_text(&view.session.title),
        "branch_name":aw::presentation::safe_text(&view.branch.name),
        "head":view.branch.head,"revision":view.branch.revision,"turns":turns,
        "omitted_turns":omitted_turns,"needs_inspection":view.history.needs_reconciliation,"read_only":true
    }))?;
    let Some((query, mut positions)) = private else {
        return Ok(snapshot);
    };
    if turns
        .iter()
        .map(|t| t.id)
        .ne(query.turn_ids.iter().copied())
    {
        return Err(error(Code::Conflict, "remote Agent window changed"));
    }
    positions.retain(|&index| turns[index].prompt.contains(&query.search));
    Ok(query.result(&positions))
}

/// Never forward a remote peer's extra fields or positions into another view.
pub(super) fn validate_prompt_reply(
    request: &MachineReadRequest,
    reply: &MachineReadResponse,
) -> aw::Result<()> {
    let MachineReadRequest::RemoteWorkspace {
        workspace:
            RemoteWorkspaceRequest::View {
                source_id,
                scope_id,
                request: RemoteWorkspaceViewRequest::AgentPromptHistory(query),
            },
    } = request
    else {
        return Ok(());
    };
    let invalid = || Error::Protocol("invalid remote Agent prompt positions");
    let MachineReadResponse::RemoteWorkspace { workspace } = reply else {
        return Err(invalid());
    };
    let envelope = match workspace {
        RemoteWorkspaceResponse::View { envelope } => envelope,
        RemoteWorkspaceResponse::Error {
            source_id: None,
            scope_id: None,
            code: Code::Denied,
            ..
        } => return Ok(()),
        RemoteWorkspaceResponse::Error {
            source_id: Some(source),
            scope_id: Some(scope),
            ..
        } if source == source_id && scope == scope_id => return Ok(()),
        _ => return Err(invalid()),
    };
    let indices = envelope["result"]["turn_indices"]
        .as_array()
        .ok_or_else(invalid)?;
    let mut limit = query.turn_ids.len();
    if limit > MAX_WORKSPACE_AGENT_TURNS || indices.len() > limit {
        return Err(invalid());
    }
    let mut positions = Vec::with_capacity(indices.len());
    for index in indices {
        let i = index
            .as_u64()
            .and_then(|i| usize::try_from(i).ok())
            .filter(|i| *i < limit)
            .ok_or_else(invalid)?;
        positions.push(i);
        limit = i;
    }
    let expected = json!({
        "source_id":source_id,"scope_id":scope_id,"result":query.result(&positions)
    });
    if *envelope != expected {
        return Err(invalid());
    }
    Ok(())
}

fn actor(auth: &AuthenticatedStableUser) -> aw::Result<PrincipalId> {
    // Reconstruct from the authenticated stable user, not from the request,
    // target service's actor, or any label.
    let actor = aw_store::stable_user_principal(&auth.user_id)?;
    if auth.method != "device_key" || actor.as_str() != auth.stable_principal {
        return Err(Error::Denied("remote Agent identity mismatch"));
    }
    Ok(actor)
}

pub(super) fn response(
    store: &SessionStore,
    auth: &AuthenticatedStableUser,
    workspace_id: &str,
    projection: Option<&dyn RemoteWorkspaceProjection>,
    request: &RemoteWorkspaceRequest,
) -> aw::Result<MachineReadResponse> {
    let actor = actor(auth)?;
    let projection = projection.ok_or(Error::Denied("remote Workspace projection unavailable"))?;
    let result = match request {
        RemoteWorkspaceRequest::Capabilities {
            permission: RemoteViewPermission::Agents,
        } => projection
            .capabilities(RemoteViewPermission::Agents)
            .map(|capabilities| RemoteWorkspaceResponse::Capabilities { capabilities }),
        RemoteWorkspaceRequest::View {
            source_id,
            scope_id,
            request,
        } => (|| {
            let caps = projection.capabilities(RemoteViewPermission::Agents)?;
            if caps["agents"] != true {
                return Err(error(Code::Denied, "remote Agent views not enabled"));
            }
            if caps["source_id"].as_str() != Some(source_id) {
                return Err(error(
                    Code::SourceChanged,
                    "remote Workspace source changed",
                ));
            }
            if caps["view_root"]["id"].as_str() != Some(scope_id) {
                return Err(error(Code::ScopeChanged, "remote Agent scope changed"));
            }
            let result = project(store, &actor, workspace_id, request)?;
            Ok(RemoteWorkspaceResponse::View {
                envelope: json!({
                    "source_id":source_id,"scope_id":scope_id,"result":result
                }),
            })
        })(),
        _ => Err(error(
            Code::Denied,
            "remote Agent reader requires exact permission",
        )),
    };
    let workspace = result.unwrap_or_else(|failure| {
        let (source_id, scope_id) = match request {
            RemoteWorkspaceRequest::View {
                source_id,
                scope_id,
                ..
            } => (Some(source_id.clone()), Some(scope_id.clone())),
            _ => (None, None),
        };
        RemoteWorkspaceResponse::Error {
            source_id,
            scope_id,
            code: failure.code,
            message: failure.message.into(),
        }
    });
    Ok(MachineReadResponse::RemoteWorkspace { workspace })
}

/// Recheck disclosure before the final device/grant and lease checks.
pub(super) fn authorize_publication(
    store: &SessionStore,
    auth: &AuthenticatedStableUser,
    workspace_id: &str,
    projection: Option<&dyn RemoteWorkspaceProjection>,
    request: &MachineReadRequest,
    prepared: &MachineReadResponse,
) -> aw::Result<()> {
    let MachineReadResponse::RemoteWorkspace {
        workspace: RemoteWorkspaceResponse::View { envelope },
    } = prepared
    else {
        return Ok(());
    };
    if let MachineReadRequest::RemoteWorkspace { workspace } = request {
        if workspace.permission() == RemoteViewPermission::AgentPromptHistory {
            // A source ACL or private audience can change without a new head.
            // Recheck the original query, including its source/scope and labels.
            let current = response(store, auth, workspace_id, projection, workspace)?;
            return match current {
                MachineReadResponse::RemoteWorkspace {
                    workspace: RemoteWorkspaceResponse::View { envelope: fresh },
                } if fresh == *envelope => Ok(()),
                _ => Err(Error::Denied("remote prompt authority or snapshot changed")),
            };
        }
    }
    let result = &envelope["result"];
    if result["store_id"].as_str() != Some(store.store_id()?.as_str()) {
        return Err(Error::Denied(
            "remote Agent State changed before publication",
        ));
    }
    let actor = actor(auth)?;
    match result["kind"].as_str() {
        Some("agents") => {
            let targets: Vec<WorkspaceAgentTarget> =
                serde_json::from_value(result["targets"].clone())
                    .map_err(|_| Error::Denied("remote Agent targets unavailable"))?;
            store.authorize_workspace_agent_views(
                &actor,
                workspace_id,
                targets
                    .iter()
                    .map(|target| (target.session_id.as_str(), target.branch_id.as_str())),
            )
        }
        Some("agent") => {
            let session = result["session_id"]
                .as_str()
                .ok_or(Error::Denied("remote Agent identity unavailable"))?;
            let branch = result["branch_id"]
                .as_str()
                .ok_or(Error::Denied("remote Agent identity unavailable"))?;
            store.authorize_workspace_agent_views(&actor, workspace_id, [(session, branch)])
        }
        _ => Err(Error::Denied("remote Agent projection unavailable")),
    }
    .map_err(|_| Error::Denied("remote Agent authority changed before publication"))
}
