use crate::{
    db, id, json, now, stable_user_principal, user_for_principal, AuthenticatedStableUser,
    SessionStore,
};
use aw_agent_core::{
    input_history::{InputHistory, View},
    Error, PrincipalId, Result, Turn,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const MAX_TTL_SECS: u64 = 60 * 60;
const MIN_TTL_SECS: u64 = 5;
const MAX_ACTIVE_GRANTS: i64 = 32;
const MAX_LISTED_GRANTS: usize = 128;

// Same authority for inspection and revocation. The local continuity
// accepter can withdraw grants from its exact imported device binding;
// replica-only membership is never elevated to a Domain role.
const GRANT_MANAGER: &str = "(g.user_id=?1 OR EXISTS(
    SELECT 1 FROM domain_memberships m
    WHERE m.domain_id=g.domain_id AND m.user_id=?1 AND m.status='active'
      AND m.role IN ('owner','admin')
) OR EXISTS(
    SELECT 1 FROM portable_identity_bindings b
    JOIN identity_continuity_grants ic
      ON ic.domain_id=b.domain_id AND ic.source_node_id=b.source_node_id
    WHERE b.binding_id=g.device_binding_id AND b.domain_id=g.domain_id
      AND b.user_id=g.user_id AND b.kind='device_key'
      AND b.device_id=g.device_id AND b.public_key=g.device_public_key
      AND ic.accepted_by_user_id=?1
))";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteViewPermission {
    Files,
    Git,
    Agents,
    AgentPromptHistory,
}

impl RemoteViewPermission {
    /// Private filtering supplements, never substitutes for, the Agent reader.
    pub fn valid_set(permissions: &BTreeSet<Self>) -> bool {
        (1..=3).contains(&permissions.len())
            && (!permissions.contains(&Self::AgentPromptHistory)
                || permissions.contains(&Self::Agents))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteViewGrantState {
    Active,
    Revoked,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteViewGrant {
    pub grant_id: String,
    pub domain_id: String,
    pub workspace_id: String,
    pub workspace_revision: u64,
    pub workspace_policy_revision: u64,

    pub target_machine_id: String,
    pub target_machine_node_id: String,
    pub target_machine_security_epoch: u64,
    pub target_machine_capability_revision: u64,

    pub requester_machine_id: String,
    pub requester_machine_node_id: String,
    pub requester_machine_security_epoch: u64,
    pub requester_machine_capability_revision: u64,

    pub peer_id: String,
    pub peer_node_id: String,
    pub peer_security_epoch: u64,
    pub peer_public_key: String,

    pub user_id: String,
    pub stable_principal: String,
    pub user_security_epoch: u64,
    pub domain_policy_revision: u64,
    pub domain_security_epoch: u64,

    pub device_binding_id: String,
    pub device_id: String,
    pub device_public_key: String,

    pub permissions: BTreeSet<RemoteViewPermission>,
    pub state: RemoteViewGrantState,
    pub revision: u64,
    pub issued_at: i64,
    pub expires_at: i64,
    pub updated_at: i64,
    pub revoked_at: Option<i64>,
}

/// Authorized, display-only Agent discovery in one locally hosted Workspace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceAgentTarget {
    pub session_id: String,
    pub branch_id: String,
    pub title: String,
    pub branch_name: String,
}

const MAX_WORKSPACE_AGENT_SCAN: usize = 512;
pub const MAX_WORKSPACE_AGENT_TARGETS: usize = 128;
pub const MAX_WORKSPACE_AGENT_TURNS: usize = 128;

fn opening_positions(turns: &[Turn], inputs: &InputHistory, filter: View<'_>) -> Vec<usize> {
    let first = turns.len().saturating_sub(MAX_WORKSPACE_AGENT_TURNS);
    // UserTurns needs the complete trace for purity, but only openings are visible.
    inputs
        .select(&turns[first..], filter)
        .rev()
        .filter(|input| input.index == 0)
        .map(|input| input.turn_index)
        .collect()
}

fn check_workspace_agent_host(c: &Connection, workspace_id: &str) -> Result<()> {
    crate::resources::active_local_hosted_workspace_exact_in(c, workspace_id)?
        .map(|_| ())
        .ok_or(Error::Denied("Agent view Workspace unavailable"))
}

fn workspace_agent_branch(
    c: &Connection,
    actor: &PrincipalId,
    workspace_id: &str,
    session_id: &str,
    branch_id: &str,
) -> Result<crate::BranchInfo> {
    // The Workspace's durable history may be readable even when its
    // execution placement is absent or remote. Never activate or repair it.
    let in_workspace: bool = db(c.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM sessions WHERE id=?1 AND workspace_id=?2
        )",
        params![session_id, workspace_id],
        |row| row.get(0),
    ))?;
    if !in_workspace {
        return Err(Error::Denied("Agent view unavailable in this Workspace"));
    }
    let branch = crate::branch_in(c, session_id, branch_id)?;
    if branch.id != branch_id {
        return Err(Error::Denied("Agent view requires an exact branch ID"));
    }
    // Agent ACL is the current disclosure authority, including group membership
    // and protected-source audience. Session read membership is not an ACL.
    crate::agent_owner::authorize_permission(
        c,
        actor,
        crate::agent_owner::AgentKey::new(session_id, branch_id),
        crate::AgentPermission::View,
    )?;
    Ok(branch)
}

impl SessionStore {
    /// Bounded recent discovery, never enumerates another Workspace or returns
    /// metadata before exact Agent ACL admission. The authenticated actor is
    /// supplied by the serving owner, never a client-supplied principal.
    pub fn workspace_agent_targets(
        &self,
        actor: &PrincipalId,
        workspace_id: &str,
    ) -> Result<Vec<WorkspaceAgentTarget>> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Deferred))?;
        check_workspace_agent_host(&tx, workspace_id)?;
        let mut query = db(tx.prepare(
            "SELECT a.session_id,a.branch_id FROM agent_state_current a
             JOIN sessions s ON s.id=a.session_id
             WHERE s.workspace_id=?1
             ORDER BY s.updated_at DESC,a.session_id,a.branch_id LIMIT ?2",
        ))?;
        let candidates = db(db(query.query_map(
            params![workspace_id, MAX_WORKSPACE_AGENT_SCAN as u64],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        ))?
        .collect::<rusqlite::Result<Vec<_>>>())?;
        let mut targets = Vec::new();
        for (session_id, branch_id) in candidates {
            match workspace_agent_branch(&tx, actor, workspace_id, &session_id, &branch_id) {
                Ok(branch) => {
                    let title = crate::agent_owner::title(
                        &tx,
                        crate::agent_owner::AgentKey::new(&session_id, &branch_id),
                    )?;
                    targets.push(WorkspaceAgentTarget {
                        session_id,
                        branch_id,
                        title,
                        branch_name: branch.name,
                    });
                    if targets.len() == MAX_WORKSPACE_AGENT_TARGETS {
                        break;
                    }
                }
                Err(Error::Denied(_)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(targets)
    }

    /// Reuse the idle Agent history owner under the exact hosted Workspace
    /// and branch ACL in the same read transaction. No activation or effects.
    pub fn read_workspace_agent_view(
        &self,
        actor: &PrincipalId,
        workspace_id: &str,
        session_id: &str,
        branch_id: &str,
    ) -> Result<crate::SessionView> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Deferred))?;
        check_workspace_agent_host(&tx, workspace_id)?;
        let branch = workspace_agent_branch(&tx, actor, workspace_id, session_id, branch_id)?;
        if branch.active_run.is_some() {
            return Err(Error::Conflict(
                "branch has an active or unreconciled owner run",
            ));
        }
        crate::project_agent_view_in(&tx, session_id, branch, crate::history_in)
    }

    /// Filter the exact idle owner's Agent view. Keep private attribution in
    /// the Store; indices are relative to the same recent window as the view.
    pub fn read_workspace_agent_prompt_matches(
        &self,
        actor: &PrincipalId,
        workspace_id: &str,
        session_id: &str,
        branch_id: &str,
        expected: (&str, u64),
        filter: View<'_>,
    ) -> Result<(crate::SessionView, Vec<usize>)> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Deferred))?;
        check_workspace_agent_host(&tx, workspace_id)?;
        let branch = workspace_agent_branch(&tx, actor, workspace_id, session_id, branch_id)?;
        if *actor != stable_user_principal(&crate::session_owner_user(&tx, session_id)?)?
            || matches!(filter, View::Mine(id) if id != actor.as_str())
        {
            return Err(Error::Denied(
                "remote prompt history requires the user owner",
            ));
        }
        // None requires the original Actor (not a same-user alias), a private
        // Session and Agent audience, and the original sources' current ACLs.
        let (history, inputs) = crate::input_history::read_in(&tx, actor, &branch, None)?;
        if (branch.head.as_str(), branch.revision) != expected {
            return Err(Error::Conflict("remote Agent snapshot changed"));
        }
        let positions = opening_positions(&history.turns, &inputs.into_history(), filter);
        let view = crate::project_agent_view_in(&tx, session_id, branch, |_, _, _| Ok(history))?;
        Ok((view, positions))
    }

    /// Final publication check for exactly the resources in a prepared reply.
    pub fn authorize_workspace_agent_views<'a>(
        &self,
        actor: &PrincipalId,
        workspace_id: &str,
        targets: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<()> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Deferred))?;
        check_workspace_agent_host(&tx, workspace_id)?;
        for (index, (session_id, branch_id)) in targets.into_iter().enumerate() {
            if index >= MAX_WORKSPACE_AGENT_TARGETS {
                return Err(Error::Limit("Agent view publication bound exceeded"));
            }
            workspace_agent_branch(&tx, actor, workspace_id, session_id, branch_id)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
struct PeerFence {
    id: String,
    node_id: String,
    public_key: String,
    security_epoch: u64,
}

#[derive(Clone, Debug)]
struct MachineFence {
    id: String,
    node_id: String,
    kind: String,
    status: String,
    owning_domain_id: Option<String>,
    capability_revision: u64,
    security_epoch: u64,
}

#[derive(Clone, Debug)]
struct WorkspaceFence {
    domain_id: String,
    kind: String,
    host_machine_id: Option<String>,
    policy_revision: u64,
    revision: u64,
    archived: bool,
}

#[derive(Clone, Debug)]
struct DeviceFence {
    binding_id: String,
    device_id: String,
    public_key: String,
    domain_policy_revision: u64,
}

fn state(value: &str) -> Result<RemoteViewGrantState> {
    match value {
        "active" => Ok(RemoteViewGrantState::Active),
        "revoked" => Ok(RemoteViewGrantState::Revoked),
        _ => Err(Error::Storage("invalid remote-view grant state")),
    }
}

fn grant_row(c: &Connection, grant_id: &str) -> Result<RemoteViewGrant> {
    let row = db(c
        .query_row(
            "SELECT grant_id,domain_id,workspace_id,workspace_revision,workspace_policy_revision,
                    target_machine_id,target_machine_node_id,target_machine_security_epoch,target_machine_capability_revision,
                    requester_machine_id,requester_machine_node_id,requester_machine_security_epoch,requester_machine_capability_revision,
                    peer_id,peer_node_id,peer_security_epoch,peer_public_key,
                    user_id,stable_principal,user_security_epoch,domain_policy_revision,domain_security_epoch,
                    device_binding_id,device_id,device_public_key,permissions_json,status,revision,
                    issued_at,expires_at,updated_at,revoked_at
             FROM remote_view_grants WHERE grant_id=?1",
            [grant_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, u64>(3)?,
                    r.get::<_, u64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, u64>(7)?,
                    r.get::<_, u64>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, u64>(11)?,
                    r.get::<_, u64>(12)?,
                    r.get::<_, String>(13)?,
                    r.get::<_, String>(14)?,
                    r.get::<_, u64>(15)?,
                    r.get::<_, String>(16)?,
                    r.get::<_, String>(17)?,
                    r.get::<_, String>(18)?,
                    r.get::<_, u64>(19)?,
                    r.get::<_, u64>(20)?,
                    r.get::<_, u64>(21)?,
                    r.get::<_, String>(22)?,
                    r.get::<_, String>(23)?,
                    r.get::<_, String>(24)?,
                    r.get::<_, String>(25)?,
                    r.get::<_, String>(26)?,
                    r.get::<_, u64>(27)?,
                    r.get::<_, i64>(28)?,
                    r.get::<_, i64>(29)?,
                    r.get::<_, i64>(30)?,
                    r.get::<_, Option<i64>>(31)?,
                ))
            },
        )
        .optional())?
        .ok_or(Error::Denied("remote-view grant unavailable"))?;
    let permissions = serde_json::from_str(&row.25)
        .map_err(|_| Error::Storage("invalid remote-view permission set"))?;
    Ok(RemoteViewGrant {
        grant_id: row.0,
        domain_id: row.1,
        workspace_id: row.2,
        workspace_revision: row.3,
        workspace_policy_revision: row.4,
        target_machine_id: row.5,
        target_machine_node_id: row.6,
        target_machine_security_epoch: row.7,
        target_machine_capability_revision: row.8,
        requester_machine_id: row.9,
        requester_machine_node_id: row.10,
        requester_machine_security_epoch: row.11,
        requester_machine_capability_revision: row.12,
        peer_id: row.13,
        peer_node_id: row.14,
        peer_security_epoch: row.15,
        peer_public_key: row.16,
        user_id: row.17,
        stable_principal: row.18,
        user_security_epoch: row.19,
        domain_policy_revision: row.20,
        domain_security_epoch: row.21,
        device_binding_id: row.22,
        device_id: row.23,
        device_public_key: row.24,
        permissions,
        state: state(&row.26)?,
        revision: row.27,
        issued_at: row.28,
        expires_at: row.29,
        updated_at: row.30,
        revoked_at: row.31,
    })
}

fn peer_fence(c: &Connection, node_id: &str) -> Result<PeerFence> {
    db(c.query_row(
        "SELECT peer_id,node_id,public_key,security_epoch,trust_state
             FROM awnet_peers WHERE node_id=?1",
        [node_id],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, u64>(3)?,
                r.get::<_, String>(4)?,
            ))
        },
    )
    .optional())?
    .and_then(|row| {
        (row.4 == "trusted").then_some(PeerFence {
            id: row.0,
            node_id: row.1,
            public_key: row.2,
            security_epoch: row.3,
        })
    })
    .ok_or(Error::Denied("remote-view peer is not currently trusted"))
}

fn machine_by_node(c: &Connection, node_id: &str) -> Result<MachineFence> {
    db(c.query_row(
        "SELECT machine_id,node_id,kind,status,owning_domain_id,capability_revision,security_epoch
             FROM machines WHERE node_id=?1",
        [node_id],
        |r| {
            Ok(MachineFence {
                id: r.get(0)?,
                node_id: r.get(1)?,
                kind: r.get(2)?,
                status: r.get(3)?,
                owning_domain_id: r.get(4)?,
                capability_revision: r.get(5)?,
                security_epoch: r.get(6)?,
            })
        },
    )
    .optional())?
    .ok_or(Error::Denied("remote-view Machine is not registered"))
}

fn local_machine(c: &Connection) -> Result<MachineFence> {
    let id: String = db(c.query_row(
        "SELECT value FROM store_meta WHERE key='local_machine_id'",
        [],
        |r| r.get(0),
    ))?;
    db(c.query_row(
        "SELECT machine_id,node_id,kind,status,owning_domain_id,capability_revision,security_epoch
         FROM machines WHERE machine_id=?1",
        [id],
        |r| {
            Ok(MachineFence {
                id: r.get(0)?,
                node_id: r.get(1)?,
                kind: r.get(2)?,
                status: r.get(3)?,
                owning_domain_id: r.get(4)?,
                capability_revision: r.get(5)?,
                security_epoch: r.get(6)?,
            })
        },
    ))
}

fn workspace_fence(c: &Connection, workspace_id: &str) -> Result<WorkspaceFence> {
    db(c.query_row(
        "SELECT domain_id,kind,host_machine_id,policy_revision,revision,archived_at
             FROM workspaces WHERE workspace_id=?1",
        [workspace_id],
        |r| {
            Ok(WorkspaceFence {
                domain_id: r.get(0)?,
                kind: r.get(1)?,
                host_machine_id: r.get(2)?,
                policy_revision: r.get(3)?,
                revision: r.get(4)?,
                archived: r.get::<_, Option<i64>>(5)?.is_some(),
            })
        },
    )
    .optional())?
    .ok_or(Error::Denied("remote-view Workspace is unavailable"))
}

fn validate_authenticated_device(
    c: &Connection,
    authenticated: &AuthenticatedStableUser,
) -> Result<DeviceFence> {
    if authenticated.method != "device_key"
        || authenticated.stable_principal != stable_user_principal(&authenticated.user_id)?.as_str()
    {
        return Err(Error::Denied(
            "remote view requires an exact stable device-key identity",
        ));
    }

    let user: Option<(String, u64)> = db(c
        .query_row(
            "SELECT status,security_epoch FROM users WHERE user_id=?1",
            [&authenticated.user_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional())?;
    if !matches!(user, Some((ref status, epoch)) if status == "active" && epoch == authenticated.user_security_epoch)
    {
        return Err(Error::Denied(
            "remote-view stable user identity is stale or inactive",
        ));
    }

    let domain: Option<(String, u64, u64)> = db(c
        .query_row(
            "SELECT status,policy_revision,security_epoch FROM domains WHERE domain_id=?1",
            [&authenticated.domain_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional())?;
    let Some((domain_status, domain_policy_revision, domain_security_epoch)) = domain else {
        return Err(Error::Denied(
            "remote-view Domain identity is stale or inactive",
        ));
    };
    if domain_status != "active" || domain_security_epoch != authenticated.domain_security_epoch {
        return Err(Error::Denied(
            "remote-view Domain identity is stale or inactive",
        ));
    }

    let binding: Option<(
        Option<String>,
        Option<String>,
        String,
        u64,
        u64,
        String,
        String,
    )> = db(c
        .query_row(
            "SELECT b.device_id,b.public_key,b.source_node_id,b.user_security_epoch,
                    b.domain_security_epoch,b.status,g.status
             FROM portable_identity_bindings b
             JOIN identity_continuity_grants g
               ON g.domain_id=b.domain_id AND g.source_node_id=b.source_node_id
             WHERE b.binding_id=?1 AND b.domain_id=?2 AND b.user_id=?3
               AND b.kind='device_key'",
            params![
                authenticated.binding_id,
                authenticated.domain_id,
                authenticated.user_id
            ],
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
        Some(device_id),
        Some(public_key),
        source_node_id,
        user_epoch,
        domain_epoch,
        binding_state,
        grant_state,
    )) = binding
    else {
        return Err(Error::Denied(
            "remote-view device binding is unavailable or incomplete",
        ));
    };
    if binding_state != "active"
        || grant_state != "active"
        || user_epoch != authenticated.user_security_epoch
        || domain_epoch != authenticated.domain_security_epoch
    {
        return Err(Error::Denied(
            "remote-view device binding is stale or revoked",
        ));
    }
    let local_member: bool = db(c.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM domain_memberships
            WHERE domain_id=?1 AND user_id=?2 AND status='active'
         )",
        params![authenticated.domain_id, authenticated.user_id],
        |r| r.get(0),
    ))?;
    // Workspace replicas intentionally do not import local Domain roles. For that
    // replica-only case, the latest active Phase-30 binding from the exact
    // recorded control AwNode is the conservative read-only membership
    // projection: source export includes only active Domain members, resync
    // revokes bindings absent from the next signed snapshot, and no owner/admin
    // role is materialized locally.
    let replica_member: bool = if local_member {
        false
    } else {
        db(c.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM workspace_replica_domains
                WHERE domain_id=?1 AND source_node_id=?2
             )",
            params![authenticated.domain_id, source_node_id],
            |r| r.get(0),
        ))?
    };
    if !local_member && !replica_member {
        return Err(Error::Denied(
            "remote-view user is no longer an active Domain member",
        ));
    }

    Ok(DeviceFence {
        binding_id: authenticated.binding_id.clone(),
        device_id,
        public_key,
        domain_policy_revision,
    })
}

impl SessionStore {
    /// Create a reconnectable read-only remote-view grant. The caller must pass
    /// peer_node_id from the same authenticated MachineLink on which the device
    /// proof was established. Pairing alone is insufficient: the peer must also
    /// be an explicitly registered active remote Machine in the authenticated
    /// user's Domain.
    pub fn issue_remote_view_grant(
        &self,
        authenticated: &AuthenticatedStableUser,
        peer_node_id: &str,
        workspace_id: &str,
        permissions: BTreeSet<RemoteViewPermission>,
        ttl_secs: u64,
    ) -> Result<RemoteViewGrant> {
        if !RemoteViewPermission::valid_set(&permissions) {
            return Err(Error::Denied("remote-view permission set is invalid"));
        }
        if !(MIN_TTL_SECS..=MAX_TTL_SECS).contains(&ttl_secs) {
            return Err(Error::Denied(
                "remote-view grant TTL must be between 5 seconds and 1 hour",
            ));
        }

        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let device = validate_authenticated_device(&tx, authenticated)?;
        let peer = peer_fence(&tx, peer_node_id)?;
        let requester = machine_by_node(&tx, peer_node_id)?;
        if requester.kind != "remote"
            || requester.status != "active"
            || requester.owning_domain_id.as_deref() != Some(authenticated.domain_id.as_str())
        {
            return Err(Error::Denied(
                "remote-view requester is not an active registered Machine in this Domain",
            ));
        }

        let target = local_machine(&tx)?;
        if target.kind != "local" || target.status != "active" {
            return Err(Error::Denied(
                "remote-view target Machine is not locally active",
            ));
        }

        let workspace = workspace_fence(&tx, workspace_id)?;
        if workspace.archived
            || workspace.kind != "hosted"
            || workspace.domain_id != authenticated.domain_id
            || workspace.host_machine_id.as_deref() != Some(target.id.as_str())
        {
            return Err(Error::Denied(
                "remote-view Workspace is not an active hosted Workspace on this Machine",
            ));
        }

        let issued_at = now();
        let active: i64 = db(tx.query_row(
            "SELECT count(*) FROM remote_view_grants
             WHERE user_id=?1 AND status='active' AND expires_at>?2",
            params![authenticated.user_id, issued_at],
            |r| r.get(0),
        ))?;
        if active >= MAX_ACTIVE_GRANTS {
            return Err(Error::Limit("remote-view active grant limit reached"));
        }

        let ttl_micros = i64::try_from(ttl_secs)
            .ok()
            .and_then(|ttl| ttl.checked_mul(1_000_000))
            .ok_or(Error::Limit("remote-view grant expiry overflow"))?;
        let expires_at = issued_at
            .checked_add(ttl_micros)
            .ok_or(Error::Limit("remote-view grant expiry overflow"))?;
        let grant_id = id("rvg")?;
        db(tx.execute(
            "INSERT INTO remote_view_grants(
                grant_id,domain_id,workspace_id,workspace_revision,workspace_policy_revision,
                target_machine_id,target_machine_node_id,target_machine_security_epoch,target_machine_capability_revision,
                requester_machine_id,requester_machine_node_id,requester_machine_security_epoch,requester_machine_capability_revision,
                peer_id,peer_node_id,peer_security_epoch,peer_public_key,
                user_id,stable_principal,user_security_epoch,domain_policy_revision,domain_security_epoch,
                device_binding_id,device_id,device_public_key,permissions_json,status,revision,
                issued_at,expires_at,updated_at
             ) VALUES(
                ?1,?2,?3,?4,?5,
                ?6,?7,?8,?9,
                ?10,?11,?12,?13,
                ?14,?15,?16,?17,
                ?18,?19,?20,?21,?22,
                ?23,?24,?25,?26,'active',1,
                ?27,?28,?27
             )",
            params![
                grant_id,
                authenticated.domain_id,
                workspace_id,
                workspace.revision,
                workspace.policy_revision,
                target.id,
                target.node_id,
                target.security_epoch,
                target.capability_revision,
                requester.id,
                requester.node_id,
                requester.security_epoch,
                requester.capability_revision,
                peer.id,
                peer.node_id,
                peer.security_epoch,
                peer.public_key,
                authenticated.user_id,
                authenticated.stable_principal,
                authenticated.user_security_epoch,
                device.domain_policy_revision,
                authenticated.domain_security_epoch,
                device.binding_id,
                device.device_id,
                device.public_key,
                json(&permissions)?,
                issued_at,
                expires_at
            ],
        ))?;
        db(tx.commit())?;
        grant_row(&c, &grant_id)
    }

    /// Revalidate every durable authority fact for one remote-view read. A new
    /// tunnel/connection may reuse an unexpired grant, but a different peer,
    /// revoked device/source trust, changed user/Domain policy or security epoch,
    /// Machine/Workspace revision, or membership loss cannot.
    pub fn authorize_remote_view(
        &self,
        grant_id: &str,
        authenticated: &AuthenticatedStableUser,
        signed_peer_node_id: &str,
        permission: RemoteViewPermission,
    ) -> Result<RemoteViewGrant> {
        let c = self.connection()?;
        let grant = grant_row(&c, grant_id)?;
        if grant.state != RemoteViewGrantState::Active || grant.expires_at <= now() {
            return Err(Error::Denied("remote-view grant is revoked or expired"));
        }
        if !RemoteViewPermission::valid_set(&grant.permissions)
            || !grant.permissions.contains(&permission)
        {
            return Err(Error::Denied(
                "remote-view grant does not permit this read surface",
            ));
        }

        let device = validate_authenticated_device(&c, authenticated)?;
        if grant.user_id != authenticated.user_id
            || grant.stable_principal != authenticated.stable_principal
            || grant.user_security_epoch != authenticated.user_security_epoch
            || grant.domain_id != authenticated.domain_id
            || grant.domain_policy_revision != device.domain_policy_revision
            || grant.domain_security_epoch != authenticated.domain_security_epoch
            || grant.device_binding_id != device.binding_id
            || grant.device_id != device.device_id
            || grant.device_public_key != device.public_key
        {
            return Err(Error::Denied(
                "remote-view authenticated device/user no longer matches the grant",
            ));
        }

        let peer = peer_fence(&c, signed_peer_node_id)?;
        if grant.peer_id != peer.id
            || grant.peer_node_id != peer.node_id
            || grant.peer_security_epoch != peer.security_epoch
            || grant.peer_public_key != peer.public_key
        {
            return Err(Error::Denied(
                "remote-view peer identity changed since grant issue",
            ));
        }

        let requester = machine_by_node(&c, signed_peer_node_id)?;
        if requester.kind != "remote"
            || requester.status != "active"
            || requester.owning_domain_id.as_deref() != Some(grant.domain_id.as_str())
            || grant.requester_machine_id != requester.id
            || grant.requester_machine_node_id != requester.node_id
            || grant.requester_machine_security_epoch != requester.security_epoch
            || grant.requester_machine_capability_revision != requester.capability_revision
        {
            return Err(Error::Denied(
                "remote-view requester Machine changed since grant issue",
            ));
        }

        let target = local_machine(&c)?;
        if target.kind != "local"
            || target.status != "active"
            || grant.target_machine_id != target.id
            || grant.target_machine_node_id != target.node_id
            || grant.target_machine_security_epoch != target.security_epoch
            || grant.target_machine_capability_revision != target.capability_revision
        {
            return Err(Error::Denied(
                "remote-view target Machine changed since grant issue",
            ));
        }

        let workspace = workspace_fence(&c, &grant.workspace_id)?;
        if workspace.archived
            || workspace.kind != "hosted"
            || workspace.domain_id != grant.domain_id
            || workspace.host_machine_id.as_deref() != Some(target.id.as_str())
            || workspace.revision != grant.workspace_revision
            || workspace.policy_revision != grant.workspace_policy_revision
        {
            return Err(Error::Denied(
                "remote-view Workspace changed since grant issue",
            ));
        }

        Ok(grant)
    }

    /// List bounded recent grants for an exact Workspace, visible only to
    /// their grantee, Domain owner/admin or exact continuity accepter.
    /// Active, unexpired grants sort first. This describes persisted rows,
    /// not current read authorization; every read revalidates all fences.
    pub fn remote_view_grants(
        &self,
        actor: &PrincipalId,
        workspace_id: &str,
    ) -> Result<Vec<RemoteViewGrant>> {
        let c = self.connection()?;
        let user =
            user_for_principal(&c, actor)?.ok_or(Error::Denied("remote-view grant unavailable"))?;
        let query = format!(
            "SELECT g.grant_id FROM remote_view_grants g
             WHERE g.workspace_id=?2 AND {GRANT_MANAGER}
             ORDER BY (g.status='active' AND g.expires_at>?3) DESC,
                      g.issued_at DESC,g.grant_id DESC LIMIT ?4"
        );
        let mut q = db(c.prepare(&query))?;
        let ids = db(db(q
            .query_map(params![user, workspace_id, now(), MAX_LISTED_GRANTS], |r| {
                r.get::<_, String>(0)
            }))?
        .collect::<rusqlite::Result<Vec<_>>>())?;
        ids.iter().map(|id| grant_row(&c, id)).collect()
    }

    /// Exact inspection, including expired and revoked rows.
    pub fn remote_view_grant(
        &self,
        actor: &PrincipalId,
        grant_id: &str,
    ) -> Result<RemoteViewGrant> {
        let c = self.connection()?;
        managed_grant(&c, actor, grant_id).map(|(_, grant)| grant)
    }

    /// Explicit persisted revocation, using the exact same management scope
    /// as inspection. No renewal or change to other grants or Domain roles.
    pub fn revoke_remote_view_grant(
        &self,
        actor: &PrincipalId,
        grant_id: &str,
    ) -> Result<RemoteViewGrant> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (actor_user, grant) = managed_grant(&tx, actor, grant_id)?;
        if grant.state != RemoteViewGrantState::Active {
            return Err(Error::Conflict("remote-view grant already revoked"));
        }
        let at = now();
        db(tx.execute(
            "UPDATE remote_view_grants
             SET status='revoked',revision=revision+1,updated_at=?1,revoked_at=?1
             WHERE grant_id=?2 AND status='active'",
            params![at, grant_id],
        ))?;
        crate::identity_continuity::security_audit(
            &tx,
            &actor_user,
            "remote_view.grant_revoked",
            "remote_view_grant",
            Some(grant_id),
            serde_json::json!({"workspace_id": grant.workspace_id}),
        )?;
        db(tx.commit())?;
        grant_row(&c, grant_id)
    }
}

fn managed_grant(
    c: &Connection,
    actor: &PrincipalId,
    grant_id: &str,
) -> Result<(String, RemoteViewGrant)> {
    let user =
        user_for_principal(c, actor)?.ok_or(Error::Denied("remote-view grant unavailable"))?;
    let query = format!(
        "SELECT EXISTS(SELECT 1 FROM remote_view_grants g
         WHERE g.grant_id=?2 AND {GRANT_MANAGER})"
    );
    let allowed: bool = db(c.query_row(&query, params![user, grant_id], |r| r.get(0)))?;
    if !allowed {
        return Err(Error::Denied("remote-view grant unavailable"));
    }
    Ok((user, grant_row(c, grant_id)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SessionBinding;
    use sha2::{Digest, Sha256};
    use std::path::PathBuf;

    struct Fixture {
        store: SessionStore,
        owner: PrincipalId,
        authenticated: AuthenticatedStableUser,
        peer_node: String,
        workspace_id: String,
    }

    fn binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/fixture"),
            tool_root: PathBuf::from("/fixture"),
            system_prompt: String::new(),
            profile_hint: "fixture".into(),
            model_hint: "fixture".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    fn node_for(byte: u8) -> (String, String) {
        let raw = [byte; 32];
        (
            format!("node_{:x}", Sha256::digest(raw)),
            raw.iter().map(|value| format!("{value:02x}")).collect(),
        )
    }

    fn fixture() -> Fixture {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("internal:remote-view:owner").unwrap();
        store
            .create(&owner, "remote-view fixture", binding())
            .unwrap();

        let domain = store.default_domain(&owner).unwrap();
        let workspace = store.local_workspace(&owner, Some(&domain.id)).unwrap();
        let (peer_node, peer_key) = node_for(0x11);
        store
            .trust_awnet_peer(&peer_node, &peer_key, "requester")
            .unwrap();
        store
            .register_remote_machine(&owner, Some(&domain.id), &peer_node, Some("requester"))
            .unwrap();

        let device_key = "22".repeat(32);
        let device = store
            .register_identity_device_key(&owner, &device_key)
            .unwrap();
        let user = store.current_user(&owner).unwrap();
        let domain = store.default_domain(&owner).unwrap();
        let binding_id = "p_remote_view_fixture".to_owned();
        {
            let c = store.connection().unwrap();
            c.execute(
                "INSERT INTO identity_continuity_grants(
                    grant_id,domain_id,source_node_id,status,accepted_by_user_id,revision,accepted_at
                 ) VALUES('icg_remote_view',?1,?2,'active',?3,1,?4)",
                params![domain.id, peer_node, user.user_id, now()],
            )
            .unwrap();
            c.execute(
                "INSERT INTO portable_identity_bindings(
                    binding_id,domain_id,user_id,source_store_id,source_node_id,kind,binding_key,
                    device_id,public_key,user_security_epoch,domain_security_epoch,verified_at,
                    binding_sha256,status,imported_at
                 ) VALUES(?1,?2,?3,'source_store',?4,'device_key','device:remote-view',
                    ?5,?6,?7,?8,?9,?10,'active',?9)",
                params![
                    binding_id,
                    domain.id,
                    user.user_id,
                    peer_node,
                    device.device_id,
                    device.public_key,
                    user.security_epoch,
                    domain.security_epoch,
                    now(),
                    "a".repeat(64)
                ],
            )
            .unwrap();
        }
        let authenticated = AuthenticatedStableUser {
            user_id: user.user_id.clone(),
            stable_principal: stable_user_principal(&user.user_id)
                .unwrap()
                .as_str()
                .to_owned(),
            domain_id: domain.id,
            domain_role: Some("owner".into()),
            user_security_epoch: user.security_epoch,
            domain_security_epoch: domain.security_epoch,
            method: "device_key".into(),
            binding_id,
        };
        Fixture {
            store,
            owner,
            authenticated,
            peer_node,
            workspace_id: workspace.id,
        }
    }

    fn issue(f: &Fixture) -> RemoteViewGrant {
        f.store
            .issue_remote_view_grant(
                &f.authenticated,
                &f.peer_node,
                &f.workspace_id,
                BTreeSet::from([RemoteViewPermission::Files, RemoteViewPermission::Git]),
                60,
            )
            .unwrap()
    }

    #[test]
    fn remote_agent_workspace_views_use_current_branch_acl_not_session_membership() {
        let f = fixture();
        let store = &f.store;
        let owner = &f.owner;
        let workspace = &f.workspace_id;
        let mut target = store
            .workspace_agent_targets(owner, workspace)
            .unwrap()
            .pop()
            .unwrap();
        let agent = store
            .branch_agent_snapshot(owner, &target.session_id, &target.branch_id)
            .unwrap();
        target.title = "Renamed Agent".into();
        store
            .agent_edit(owner, &agent.canonical_ref, agent.rev, &target.title)
            .unwrap();
        let before = store
            .read_workspace_agent_view(owner, workspace, &target.session_id, &target.branch_id)
            .unwrap();
        assert_eq!(before.session.title, target.title);
        assert_ne!(
            store.session(owner, &target.session_id).unwrap().title,
            target.title
        );

        let other = store
            .create_workspace(owner, Some(&f.authenticated.domain_id), "Other workspace")
            .unwrap();
        let (foreign, foreign_branch) = store
            .create_in_workspace(owner, "Foreign", binding(), None, Some(&other.id), None)
            .unwrap();
        assert!(store
            .read_workspace_agent_view(owner, workspace, &foreign.id, &foreign_branch.id)
            .is_err());
        assert!(store
            .read_workspace_agent_view(owner, workspace, &target.session_id, "main")
            .is_err());
        assert_eq!(
            store.workspace_agent_targets(owner, workspace).unwrap(),
            vec![target.clone()]
        );

        let member = PrincipalId::new("internal:remote-view:member").unwrap();
        store
            .grant(owner, &target.session_id, &member, Some(false))
            .unwrap();
        assert!(store
            .read_branch_view(&member, &target.session_id, &target.branch_id)
            .is_ok());
        assert!(store
            .workspace_agent_targets(&member, workspace)
            .unwrap()
            .is_empty());
        assert!(store
            .read_workspace_agent_view(&member, workspace, &target.session_id, &target.branch_id)
            .is_err());

        let revision = store
            .agent_public_revision(owner, &target.session_id, &target.branch_id)
            .unwrap();
        let revision = store
            .set_agent_collaboration_access(
                owner,
                &target.session_id,
                &target.branch_id,
                &member,
                crate::SessionParticipationPermissions::VIEW_ONLY,
                revision,
            )
            .unwrap();
        assert_eq!(
            store.workspace_agent_targets(&member, workspace).unwrap(),
            vec![target.clone()]
        );
        let read = store
            .read_workspace_agent_view(&member, workspace, &target.session_id, &target.branch_id)
            .unwrap();
        assert_eq!(
            (read.branch.head, read.branch.revision),
            (before.branch.head, before.branch.revision)
        );
        store
            .authorize_workspace_agent_views(
                &member,
                workspace,
                [(target.session_id.as_str(), target.branch_id.as_str())],
            )
            .unwrap();

        // Removing only Agent View, while retaining legacy Session membership
        // and the same branch head, withdraws discovery, reads and publication.
        store
            .set_agent_collaboration_access(
                owner,
                &target.session_id,
                &target.branch_id,
                &member,
                crate::SessionParticipationPermissions::default(),
                revision,
            )
            .unwrap();
        assert!(store
            .workspace_agent_targets(&member, workspace)
            .unwrap()
            .is_empty());
        assert!(store
            .authorize_workspace_agent_views(
                &member,
                workspace,
                [(target.session_id.as_str(), target.branch_id.as_str())]
            )
            .is_err());
        assert!(store
            .read_workspace_agent_view(&member, workspace, &target.session_id, &target.branch_id)
            .is_err());
        assert!(store
            .read_branch_view(&member, &target.session_id, &target.branch_id)
            .is_ok());

        let files_git = issue(&f);
        assert!(store
            .authorize_remote_view(
                &files_git.grant_id,
                &f.authenticated,
                &f.peer_node,
                RemoteViewPermission::Agents
            )
            .is_err());
        let agent_grant = store
            .issue_remote_view_grant(
                &f.authenticated,
                &f.peer_node,
                workspace,
                BTreeSet::from([RemoteViewPermission::Agents]),
                60,
            )
            .unwrap();
        assert!(store
            .authorize_remote_view(
                &agent_grant.grant_id,
                &f.authenticated,
                &f.peer_node,
                RemoteViewPermission::Agents
            )
            .is_ok());
        assert!(store
            .authorize_remote_view(
                &agent_grant.grant_id,
                &f.authenticated,
                &f.peer_node,
                RemoteViewPermission::Files
            )
            .is_err());
    }

    #[tokio::test]
    async fn remote_prompt_positions_exclude_omitted_openings_and_hidden_updates() -> Result<()> {
        use aw_agent_core::{
            input_history::{Origin, RestoredInputs, Source},
            Message, Role,
        };
        let mut agent = crate::input_history::tests::new_agent()?;
        let turn = agent
            .prompt("same", std::future::pending(), |_| Ok(()))
            .await?;
        let mut turns = vec![turn; MAX_WORKSPACE_AGENT_TURNS + 1];
        for (index, turn) in turns.iter_mut().enumerate() {
            turn.id = index as u64 + 1;
        }
        turns[1].context_messages = vec![
            Message::text(2048, Role::User, "same"),
            Message::text(2049, Role::User, "hidden"),
        ];
        let mut sources = RestoredInputs::default();
        sources.record(1, 0, Source::new(Origin::Human), None);
        sources.record(2, 0, Source::new(Origin::Human), None);
        sources.record(2, 1, Source::new(Origin::Automation), None);
        let inputs = sources.into_history();
        let positions = |filter| opening_positions(&turns, &inputs, filter);
        assert_eq!(positions(View::UserMessages), [0]);
        assert!(positions(View::UserTurns).is_empty());
        assert!(positions(View::Origin(Origin::Automation)).is_empty());
        assert_eq!(positions(View::All).len(), MAX_WORKSPACE_AGENT_TURNS);
        Ok(())
    }

    #[test]
    fn remote_prompt_history_needs_both_grants_and_the_original_private_user() {
        let f = fixture();
        let store = &f.store;
        let history = RemoteViewPermission::AgentPromptHistory;
        let agents = RemoteViewPermission::Agents;
        let issue = |permissions| {
            store.issue_remote_view_grant(
                &f.authenticated,
                &f.peer_node,
                &f.workspace_id,
                permissions,
                60,
            )
        };
        let allowed = |grant: &RemoteViewGrant| {
            store.authorize_remote_view(&grant.grant_id, &f.authenticated, &f.peer_node, history)
        };
        assert!(issue(BTreeSet::from([history])).is_err());
        assert!(allowed(&issue(BTreeSet::from([agents])).unwrap()).is_err());
        let grant = issue(BTreeSet::from([agents, history])).unwrap();
        assert!(allowed(&grant).is_ok());

        let user = stable_user_principal(&f.authenticated.user_id).unwrap();
        let read = |actor: &PrincipalId, branch: &crate::BranchInfo| {
            store.read_workspace_agent_prompt_matches(
                actor,
                &f.workspace_id,
                &branch.session_id,
                &branch.id,
                (&branch.head, branch.revision),
                View::All,
            )
        };
        let (_, alias) = store.create(&f.owner, "same user", binding()).unwrap();
        assert!(read(&user, &alias).is_err());
        assert!(read(&f.owner, &alias).is_err());
        let (session, mut branch) = store.create(&user, "owner", binding()).unwrap();
        assert!(read(&user, &branch).unwrap().1.is_empty());
        branch.revision += 1;
        assert!(read(&user, &branch).is_err());
        branch.revision -= 1;
        let member = PrincipalId::new("internal:remote-view:member").unwrap();
        store
            .grant(&user, &session.id, &member, Some(false))
            .unwrap();
        assert!(read(&user, &branch).is_err());
        store
            .revoke_remote_view_grant(&user, &grant.grant_id)
            .unwrap();
        assert!(allowed(&grant).is_err());
    }

    #[test]
    fn remote_view_grant_is_reconnectable_only_for_exact_read_identity() {
        let f = fixture();
        let grant = issue(&f);
        assert_eq!(grant.state, RemoteViewGrantState::Active);
        assert_eq!(
            f.store
                .authorize_remote_view(
                    &grant.grant_id,
                    &f.authenticated,
                    &f.peer_node,
                    RemoteViewPermission::Files,
                )
                .unwrap()
                .grant_id,
            grant.grant_id
        );
        assert!(f
            .store
            .authorize_remote_view(
                &grant.grant_id,
                &f.authenticated,
                &f.peer_node,
                RemoteViewPermission::Git,
            )
            .is_ok());

        let (other_node, other_key) = node_for(0x33);
        f.store
            .trust_awnet_peer(&other_node, &other_key, "unregistered")
            .unwrap();
        assert!(f
            .store
            .authorize_remote_view(
                &grant.grant_id,
                &f.authenticated,
                &other_node,
                RemoteViewPermission::Files,
            )
            .is_err());
        assert!(f
            .store
            .issue_remote_view_grant(
                &f.authenticated,
                &other_node,
                &f.workspace_id,
                BTreeSet::from([RemoteViewPermission::Files]),
                60,
            )
            .is_err());
    }

    #[test]
    fn remote_view_grant_revocation_scrubs_future_authorization() {
        let f = fixture();
        let grant = issue(&f);
        assert!(f
            .store
            .authorize_remote_view(
                &grant.grant_id,
                &f.authenticated,
                &f.peer_node,
                RemoteViewPermission::Files,
            )
            .is_ok());
        let revoked = f
            .store
            .revoke_remote_view_grant(&f.owner, &grant.grant_id)
            .unwrap();
        assert_eq!(revoked.state, RemoteViewGrantState::Revoked);
        assert_eq!(revoked.revision, grant.revision + 1);
        assert!(f
            .store
            .authorize_remote_view(
                &grant.grant_id,
                &f.authenticated,
                &f.peer_node,
                RemoteViewPermission::Files,
            )
            .is_err());
    }

    #[test]
    fn remote_view_management_is_exact_and_revokes_only_selected_grant() {
        let f = fixture();
        let grant = issue(&f);
        let sibling = issue(&f);
        let operator = PrincipalId::new("internal:remote-view:accepter").unwrap();
        let other = PrincipalId::new("internal:remote-view:unrelated").unwrap();
        let operator_user = f.store.current_user(&operator).unwrap();
        f.store.current_user(&other).unwrap();
        {
            let c = f.store.connection().unwrap();
            c.execute(
                "UPDATE identity_continuity_grants SET accepted_by_user_id=?1
                 WHERE grant_id='icg_remote_view'",
                [&operator_user.user_id],
            )
            .unwrap();
        }
        // The exact accepter is not a Domain member or the grantee.
        assert_ne!(operator_user.user_id, grant.user_id);
        assert_eq!(
            f.store
                .remote_view_grants(&operator, &f.workspace_id)
                .unwrap()
                .len(),
            2
        );
        assert!(f
            .store
            .remote_view_grants(&operator, "different-workspace")
            .unwrap()
            .is_empty());
        assert!(f
            .store
            .remote_view_grants(&other, &f.workspace_id)
            .unwrap()
            .is_empty());
        assert!(matches!(
            f.store.remote_view_grant(&other, &grant.grant_id),
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            f.store.revoke_remote_view_grant(&other, &grant.grant_id),
            Err(Error::Denied(_))
        ));
        assert_eq!(
            f.store
                .remote_view_grant(&operator, &grant.grant_id)
                .unwrap(),
            grant
        );
        // A binding mismatch must not grant management of another identity.
        {
            let c = f.store.connection().unwrap();
            c.execute(
                "UPDATE remote_view_grants SET device_public_key=?1 WHERE grant_id=?2",
                params!["ff".repeat(32), sibling.grant_id],
            )
            .unwrap();
        }
        assert!(matches!(
            f.store.remote_view_grant(&operator, &sibling.grant_id),
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            f.store
                .revoke_remote_view_grant(&operator, &sibling.grant_id),
            Err(Error::Denied(_))
        ));
        {
            let c = f.store.connection().unwrap();
            c.execute(
                "UPDATE remote_view_grants SET device_public_key=?1 WHERE grant_id=?2",
                params![sibling.device_public_key, sibling.grant_id],
            )
            .unwrap();
        }
        let revoked = f
            .store
            .revoke_remote_view_grant(&operator, &grant.grant_id)
            .unwrap();
        assert_eq!(revoked.state, RemoteViewGrantState::Revoked);
        assert_eq!(revoked.revision, grant.revision + 1);
        assert!(matches!(
            f.store.revoke_remote_view_grant(&operator, &grant.grant_id),
            Err(Error::Conflict(_))
        ));
        assert_eq!(
            f.store
                .remote_view_grant(&operator, &grant.grant_id)
                .unwrap(),
            revoked
        );
        assert_eq!(
            f.store
                .remote_view_grants(&operator, &f.workspace_id)
                .unwrap()[0],
            sibling
        );
        assert_eq!(
            f.store
                .authorize_remote_view(
                    &sibling.grant_id,
                    &f.authenticated,
                    &f.peer_node,
                    RemoteViewPermission::Files
                )
                .unwrap(),
            sibling
        );
        assert!(f
            .store
            .authorize_remote_view(
                &grant.grant_id,
                &f.authenticated,
                &f.peer_node,
                RemoteViewPermission::Files
            )
            .is_err());
    }

    #[test]
    fn remote_view_grant_fails_closed_when_any_pinned_authority_changes() {
        let cases: &[(&str, &str)] = &[
            (
                "UPDATE awnet_peers SET security_epoch=security_epoch+1 WHERE node_id=?1",
                "peer",
            ),
            (
                "UPDATE machines SET capability_revision=capability_revision+1 WHERE node_id=?1",
                "requester",
            ),
            (
                "UPDATE machines SET security_epoch=security_epoch+1 WHERE kind='local'",
                "target",
            ),
            (
                "UPDATE workspaces SET revision=revision+1 WHERE workspace_id=?1",
                "workspace",
            ),
            (
                "UPDATE users SET security_epoch=security_epoch+1 WHERE user_id=?1",
                "user",
            ),
            (
                "UPDATE domains SET policy_revision=policy_revision+1 WHERE domain_id=?1",
                "domain_policy",
            ),
            (
                "UPDATE domain_memberships SET status='revoked' WHERE domain_id=?1 AND user_id=?2",
                "membership",
            ),
            (
                "UPDATE portable_identity_bindings SET status='revoked' WHERE binding_id=?1",
                "device",
            ),
            (
                "UPDATE identity_continuity_grants SET status='revoked' WHERE domain_id=?1 AND source_node_id=?2",
                "source",
            ),
        ];
        for (sql, kind) in cases {
            let f = fixture();
            let grant = issue(&f);
            {
                let c = f.store.connection().unwrap();
                match *kind {
                    "peer" | "requester" => {
                        c.execute(sql, [&f.peer_node]).unwrap();
                    }
                    "target" => {
                        c.execute(sql, []).unwrap();
                    }
                    "workspace" => {
                        c.execute(sql, [&f.workspace_id]).unwrap();
                    }
                    "user" => {
                        c.execute(sql, [&f.authenticated.user_id]).unwrap();
                    }
                    "domain_policy" => {
                        c.execute(sql, [&f.authenticated.domain_id]).unwrap();
                    }
                    "membership" => {
                        c.execute(
                            sql,
                            params![f.authenticated.domain_id, f.authenticated.user_id],
                        )
                        .unwrap();
                    }
                    "device" => {
                        c.execute(sql, [&f.authenticated.binding_id]).unwrap();
                    }
                    "source" => {
                        c.execute(sql, params![f.authenticated.domain_id, f.peer_node])
                            .unwrap();
                    }
                    _ => unreachable!(),
                }
            }
            assert!(
                f.store
                    .authorize_remote_view(
                        &grant.grant_id,
                        &f.authenticated,
                        &f.peer_node,
                        RemoteViewPermission::Files,
                    )
                    .is_err(),
                "{kind} change must fence the grant"
            );
        }

        let f = fixture();
        let grant = issue(&f);
        {
            let c = f.store.connection().unwrap();
            c.execute(
                "UPDATE remote_view_grants SET expires_at=?1 WHERE grant_id=?2",
                params![now().saturating_sub(1), grant.grant_id],
            )
            .unwrap();
        }
        assert!(f
            .store
            .authorize_remote_view(
                &grant.grant_id,
                &f.authenticated,
                &f.peer_node,
                RemoteViewPermission::Files,
            )
            .is_err());
    }
}
