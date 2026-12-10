//! Protected Agent discovery/history: authenticated device principal, never service owner.
use super::services::{
    MachineReadResponse, RemoteWorkspaceErrorCode as Code, RemoteWorkspaceProjection,
    RemoteWorkspaceProjectionError as ProjectionError, RemoteWorkspaceRequest,
    RemoteWorkspaceResponse, RemoteWorkspaceViewRequest,
};
use aw::{Error, PrincipalId};
use aw_store::{AuthenticatedStableUser, RemoteViewPermission, SessionStore, WorkspaceAgentTarget};
use serde::Serialize;
use serde_json::{json, Value};

const MAX_AGENT_VIEW_BYTES: usize = 2 * 1024 * 1024;
const MAX_AGENT_TURNS: usize = 128;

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
            "remote Agent snapshot unavailable while owner is active",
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
            let omitted_turns = view.history.turns.len().saturating_sub(MAX_AGENT_TURNS);
            // Allow-list the human-visible committed prompt, answer and outcome.
            // Never serialize a raw Turn, SessionBinding, ToolRecord, context,
            // provider receipt or principal/credential metadata.
            let turns = view
                .history
                .turns
                .into_iter()
                .skip(omitted_turns)
                .map(|turn| VisibleTurn {
                    id: turn.id,
                    prompt: aw::presentation::safe_text(&turn.prompt),
                    answer: aw::presentation::safe_text(&turn.answer),
                    outcome: turn.outcome,
                })
                .collect::<Vec<_>>();
            json!({
                "kind":"agent","store_id":store_id,"session_id":session_id,"branch_id":branch_id,
                "title":aw::presentation::safe_text(&view.session.title),
                "branch_name":aw::presentation::safe_text(&view.branch.name),
                "head":view.branch.head,"revision":view.branch.revision,"turns":turns,
                "omitted_turns":omitted_turns,"needs_inspection":view.history.needs_reconciliation,"read_only":true
            })
        }
        _ => {
            return Err(error(
                Code::Denied,
                "remote Agent reader does not permit this surface",
            ))
        }
    };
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

fn actor(auth: &AuthenticatedStableUser) -> aw::Result<PrincipalId> {
    // Reconstruct from the authenticated stable user, not from the request,
    // target service's actor, or any label.
    let actor = aw_store::stable_user_principal(&auth.user_id)?;
    if actor.as_str() != auth.stable_principal {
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

/// After projection and grant reauthorization, verify the exact branch ACLs
/// again before publication. A revoked result never leaves the serving owner.
pub(super) fn authorize_publication(
    store: &SessionStore,
    auth: &AuthenticatedStableUser,
    workspace_id: &str,
    response: &MachineReadResponse,
) -> aw::Result<()> {
    let MachineReadResponse::RemoteWorkspace {
        workspace: RemoteWorkspaceResponse::View { envelope },
    } = response
    else {
        return Ok(());
    };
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
