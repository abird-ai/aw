//! DL-200 Domain principal registry and simple user-set groups.
//!
//! Users remain the authentication/security owner. This module owns only the
//! Domain-scoped public principal namespace and reusable group membership.

use crate::resources::{self, DomainMembership};
use crate::{
    db, durability, ensure_user_for_principal, id, label, now, user_for_principal, Error,
    PrincipalId, Result, SessionStore,
};
use aw_control::PrincipalRef;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

mod change;
pub use change::{GroupChange, GroupRevision};

const MAX_GROUP_MEMBERS: usize = 512;
const MAX_GROUP_LIST: usize = 256;
// Charge roster work before deduplication, not per distinct viewer.
const MAX_AUDIENCE_MEMBERS: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DomainPrincipalInfo {
    pub reference: String,
    pub domain_handle: String,
    pub principal_handle: String,
    pub kind: String,
    pub status: String,
    pub display_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrincipalGroupInfo {
    pub reference: String,
    pub domain_handle: String,
    pub principal_handle: String,
    pub name: String,
    pub owner_user_handle: String,
    pub rev: u64,
    pub status: String,
    pub members: Vec<String>,
}

impl PrincipalGroupInfo {
    pub fn member_refs(&self) -> impl Iterator<Item = String> + '_ {
        self.members
            .iter()
            .map(|handle| canonical_ref(&self.domain_handle, handle))
    }
}

fn canonical_ref(domain: &str, handle: &str) -> String {
    format!("/d:{domain}/i:{handle}")
}

fn group_row(c: &Connection, domain: &str, handle: &str) -> Result<PrincipalGroupInfo> {
    let row: Option<(String, String, u64, String)> = db(c
        .query_row(
            "SELECT json_extract(p.display_json,'$.name'),g.owner_user_id,g.rev,p.status
             FROM domain_principals p
             JOIN principal_groups g
               ON g.domain_id=p.domain_id AND g.principal_handle=p.principal_handle
             WHERE p.domain_id=?1 AND p.principal_handle=?2 AND p.kind='group'",
            params![domain, handle],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional())?;
    let Some((name, owner_user_handle, rev, status)) = row else {
        return Err(Error::Denied("group principal unavailable"));
    };
    let mut query = db(c.prepare(
        "SELECT member_handle FROM principal_group_members
         WHERE domain_id=?1 AND group_handle=?2 AND state='active'
         ORDER BY member_handle LIMIT ?3",
    ))?;
    let rows = db(query.query_map(
        params![domain, handle, (MAX_GROUP_MEMBERS + 1) as i64],
        |row| row.get::<_, String>(0),
    ))?;
    let members = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
    if members.len() > MAX_GROUP_MEMBERS {
        return Err(Error::Limit("group membership exceeds supported bound"));
    }
    Ok(PrincipalGroupInfo {
        reference: canonical_ref(domain, handle),
        domain_handle: domain.to_owned(),
        principal_handle: handle.to_owned(),
        name,
        owner_user_handle,
        rev,
        status,
        members,
    })
}

/// Exact, active Principal metadata only. No name lookup, enrollment or roster.
pub(crate) fn group_event_store(
    c: &Connection,
    actor: &PrincipalId,
    reference: &PrincipalRef,
) -> Result<Option<String>> {
    let (domain, handle) = principal_coordinates(reference.as_str())?;
    if !resources::has_active_domain_membership(c, actor, domain)? {
        return Ok(None);
    }
    active_group_store(c, domain, handle)
}

fn active_group_store(c: &Connection, domain: &str, handle: &str) -> Result<Option<String>> {
    let mut query = db(c.prepare_cached(
        "SELECT d.authority_store_id FROM domain_principals p
         JOIN domains d ON d.domain_id=p.domain_id
         JOIN principal_groups g ON g.domain_id=p.domain_id AND g.principal_handle=p.principal_handle
         WHERE p.domain_id=?1 AND p.principal_handle=?2
           AND p.kind='group' AND p.status='active' AND g.deleted_at IS NULL",
    ))?;
    db(query
        .query_row(params![domain, handle], |row| row.get(0))
        .optional())
}

fn actor_user(c: &Connection, actor: &PrincipalId) -> Result<String> {
    user_for_principal(c, actor)?.ok_or(Error::Denied(
        "group operation requires an active known user",
    ))
}

fn principal_scope(
    c: &Connection,
    actor: &PrincipalId,
    selector: Option<&str>,
) -> Result<(DomainMembership, String)> {
    let user = actor_user(c, actor)?;
    let domain = resources::existing_domain(c, &user, selector)?;
    Ok((domain, user))
}

fn can_manage_group(
    c: &Connection,
    user: &str,
    domain: &DomainMembership,
    handle: &str,
) -> Result<()> {
    require_group_manager(c, user, domain, handle, false)
}

fn require_group_manager(
    c: &Connection,
    user: &str,
    domain: &DomainMembership,
    handle: &str,
    include_tombstone: bool,
) -> Result<()> {
    let allowed: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM principal_groups
         WHERE domain_id=?1 AND principal_handle=?2 AND (?5 OR deleted_at IS NULL)
             AND (?3 OR owner_user_id=?4))",
        params![domain.id, handle, domain.admin, user, include_tombstone],
        |row| row.get(0),
    ))?;
    if !allowed {
        return Err(Error::Denied("group unavailable or not permitted"));
    }
    Ok(())
}

pub(crate) fn principal_coordinates(reference: &str) -> Result<(&str, &str)> {
    reference
        .strip_prefix("/d:")
        .and_then(|body| body.split_once("/i:"))
        .ok_or(Error::Denied("invalid canonical principal ref"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PrincipalLookup {
    Existing,
    RegisterKnownUser,
}

pub(crate) fn resolve_principal_ref(
    c: &Connection,
    expected_domain: &str,
    reference: &str,
    lookup: PrincipalLookup,
) -> Result<(String, String)> {
    let (domain, handle) = principal_coordinates(reference)?;
    if domain != expected_domain || domain.is_empty() || handle.is_empty() || handle.contains('/') {
        return Err(Error::Denied(
            "principal ref is outside the Agent Domain or malformed",
        ));
    }
    crate::validate_agent_handle_component(domain)?;
    crate::validate_agent_handle_component(handle)?;
    let mut kind: Option<String> = db(c
        .query_row(
            "SELECT kind FROM domain_principals
             WHERE domain_id=?1 AND principal_handle=?2 AND status='active'",
            params![domain, handle],
            |row| row.get(0),
        )
        .optional())?;
    if kind.is_none() && lookup == PrincipalLookup::RegisterKnownUser {
        let active_user: bool = db(c.query_row(
            "SELECT EXISTS(SELECT 1 FROM users WHERE user_id=?1 AND status='active')",
            [handle],
            |row| row.get(0),
        ))?;
        if active_user {
            ensure_user_principal(c, domain, handle)?;
            kind = Some("user".to_owned());
        }
    }
    let kind = kind.ok_or(Error::Denied("principal unavailable"))?;
    if !matches!(kind.as_str(), "user" | "group") {
        return Err(Error::Storage("unknown stored principal kind"));
    }
    Ok((kind, handle.to_owned()))
}

/// Agent ACLs and HistoryGrants name Domain principals, not Project roles.
/// Require a live user principal even through a group. Do not enroll the
/// viewer or infer Project, roster or private harness access from this check.
pub(crate) fn active_reader_epoch(c: &Connection, domain: &str, user: &str) -> Result<Option<u64>> {
    let mut query = db(c.prepare_cached(
        "SELECT u.security_epoch FROM domain_principals p
         JOIN users u ON u.user_id=p.user_id AND u.status='active'
         JOIN domains d ON d.domain_id=p.domain_id AND d.status='active'
         WHERE p.domain_id=?1 AND p.principal_handle=?2 AND p.user_id=?2
           AND p.kind='user' AND p.status='active'",
    ))?;
    db(query
        .query_row(params![domain, user], |row| row.get(0))
        .optional())
}

pub(crate) fn ensure_user_principal(c: &Connection, domain: &str, user: &str) -> Result<()> {
    crate::validate_agent_handle_component(user)?;
    let exists: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM users WHERE user_id=?1)",
        [user],
        |row| row.get(0),
    ))?;
    if !exists {
        return Err(Error::Denied("user principal is unknown"));
    }
    let at = now();
    db(c.execute(
        "INSERT INTO domain_principals(
             domain_id,principal_handle,kind,user_id,status,display_json,created_at,updated_at
         ) VALUES(?1,?2,'user',?2,'active','{}',?3,?3)
         ON CONFLICT(domain_id,principal_handle) DO NOTHING",
        params![domain, user, at],
    ))?;
    let valid: bool = db(c.query_row(
        "SELECT EXISTS(
             SELECT 1 FROM domain_principals
             WHERE domain_id=?1 AND principal_handle=?2
               AND kind='user' AND user_id=?2 AND status='active'
         )",
        params![domain, user],
        |row| row.get(0),
    ))?;
    if !valid {
        return Err(Error::Conflict(
            "Domain principal handle already belongs to another principal",
        ));
    }
    Ok(())
}

pub(crate) fn ensure_user_principal_for_agent(
    c: &Connection,
    session: &str,
    branch: &str,
    user: &str,
) -> Result<()> {
    let domain: String = db(c.query_row(
        "SELECT domain_handle FROM agent_state_current
         WHERE session_id=?1 AND branch_id=?2",
        params![session, branch],
        |row| row.get(0),
    ))?;
    ensure_user_principal(c, &domain, user)
}

pub(crate) fn backfill_user_principals(c: &Connection) -> Result<usize> {
    let rows = {
        let mut query = db(c.prepare(
            "SELECT domain_id,user_id FROM domain_memberships
             UNION
             SELECT domain_handle,owner_handle FROM agent_state_current WHERE owner_kind='user'
             UNION
             SELECT a.domain_handle,x.principal_handle
             FROM agent_acl_current x
             JOIN agent_state_current a
               ON a.session_id=x.session_id AND a.branch_id=x.branch_id
             WHERE x.principal_kind='user'
             ORDER BY 1,2",
        ))?;
        let rows = db(query.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }))?;
        db(rows.collect::<rusqlite::Result<Vec<_>>>())?
    };
    for (domain, user) in &rows {
        ensure_user_principal(c, domain, user)?;
    }
    Ok(rows.len())
}

fn normalized_members(
    c: &Connection,
    domain: &str,
    members: &[PrincipalId],
) -> Result<BTreeSet<String>> {
    if members.len() > MAX_GROUP_MEMBERS {
        return Err(Error::Limit("group member bound exceeded"));
    }
    let mut out = BTreeSet::new();
    for member in members {
        let user = ensure_user_for_principal(c, member)?;
        ensure_user_principal(c, domain, &user)?;
        out.insert(user);
    }
    Ok(out)
}

fn replace_members(
    c: &Connection,
    domain: &str,
    handle: &str,
    members: &BTreeSet<String>,
    revision: u64,
    at: i64,
) -> Result<()> {
    db(c.execute(
        "UPDATE principal_group_members
         SET state='removed',revision=?1,updated_at=?2
         WHERE domain_id=?3 AND group_handle=?4 AND state='active'",
        params![revision, at, domain, handle],
    ))?;
    let mut upsert = db(c.prepare(
        "INSERT INTO principal_group_members(
             domain_id,group_handle,member_handle,state,revision,updated_at
         )
         SELECT ?1,?2,?3,'active',?4,?5
         FROM domain_principals p JOIN users u ON u.user_id=p.user_id
         WHERE p.domain_id=?1 AND p.principal_handle=?3 AND p.kind='user'
             AND p.status='active' AND u.status='active'
         ON CONFLICT(domain_id,group_handle,member_handle) DO UPDATE SET
             state='active',revision=excluded.revision,updated_at=excluded.updated_at",
    ))?;
    for member in members {
        if db(upsert.execute(params![domain, handle, member, revision, at]))? != 1 {
            return Err(Error::Denied("group members must resolve to active users"));
        }
    }
    Ok(())
}

fn create_group_in(
    c: &Connection,
    actor: &PrincipalId,
    membership: &DomainMembership,
    owner: &str,
    name: &str,
    resolve_users: impl FnOnce() -> Result<BTreeSet<String>>,
    receipt: Option<change::Key>,
) -> Result<String> {
    let domain = &membership.id;
    if !membership.admin {
        return Err(Error::Denied(
            "group creation requires Domain owner/admin authority",
        ));
    }
    require_group_write(c, domain)?;
    let members = resolve_users()?;
    let handle = id("grp")?;
    crate::validate_agent_handle_component(&handle)?;
    let at = now();
    db(c.execute(
        "INSERT INTO domain_principals(
             domain_id,principal_handle,kind,user_id,status,display_json,created_at,updated_at
         ) VALUES(?1,?2,'group',NULL,'active',json_object('name',?3),?4,?4)",
        params![domain, handle, name, at],
    ))?;
    db(c.execute(
        "INSERT INTO principal_groups(domain_id,principal_handle,owner_user_id,rev)
         VALUES(?1,?2,?3,1)",
        params![domain, handle, owner],
    ))?;
    replace_members(c, domain, &handle, &members, 1, at)?;
    record_group_fact(
        c,
        actor,
        &canonical_ref(domain, &handle),
        "principal.group.created",
        serde_json::json!({"domain":domain,"principal":handle,"rev":1}),
        receipt,
    )?;
    Ok(handle)
}

// The Domain quorum and its Store placement are independent constraints.
fn require_group_write(c: &Connection, domain: &str) -> Result<()> {
    crate::authority::require_domain_authority_write(c, domain)?;
    let local = crate::store_scope::StoreId::load(c)?;
    let placed: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM domains WHERE domain_id=?1 AND authority_store_id=?2)",
        params![domain, local.as_str()],
        |row| row.get(0),
    ))?;
    if !placed {
        return Err(Error::Denied("group membership authority is not local"));
    }
    Ok(())
}

fn group_for_write(
    c: &Connection,
    membership: &DomainMembership,
    user: &str,
    handle: &str,
    expected_rev: u64,
) -> Result<PrincipalGroupInfo> {
    let current = authorized_group(c, membership, user, handle)?;
    if current.rev != expected_rev {
        return Err(Error::Conflict("stale or deleted group revision"));
    }
    require_group_write(c, &membership.id)?;
    Ok(current)
}

// Projects, execution and Vault grants currently bind users, not groups.
// Retained Agents (even closed ones) can still read through their *current*
// HistoryGrant. Superseded grants and accepted Event audiences are provenance.
fn has_current_reference(c: &Connection, domain: &str, handle: &str) -> Result<bool> {
    db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM agent_state_current
             WHERE domain_handle=?1 AND owner_kind='group' AND owner_handle=?2)
         OR EXISTS(SELECT 1 FROM agent_acl_current x
             JOIN agent_state_current a USING(session_id,branch_id)
             WHERE x.principal_kind='group' AND x.principal_handle=?2 AND a.domain_handle=?1)
         OR EXISTS(SELECT 1 FROM agent_state_current a
             JOIN history_grant_principals h ON h.grant_id=a.history_grant_id
             WHERE a.domain_handle=?1 AND h.principal_kind='group' AND h.principal_handle=?2)
         OR EXISTS(SELECT 1 FROM agent_state_current
             WHERE domain_handle=?1 AND identity_handle=?2)
         OR EXISTS(SELECT 1 FROM sandboxes_current
             WHERE domain_handle=?1 AND identity_handle=?2 AND lifecycle='open')",
        params![domain, handle],
        |row| row.get(0),
    ))
}

fn record_group_fact(
    c: &Connection,
    actor: &PrincipalId,
    reference: &str,
    kind: &str,
    mut fact: serde_json::Value,
    key: Option<change::Key>,
) -> Result<()> {
    let event = match key {
        Some(key) => {
            fact["fingerprint"] = key.fingerprint.into();
            key.event
        }
        None => id("ev")?,
    };
    durability::commit_event_position_with_id(
        c,
        &event,
        &durability::tx_id()?,
        kind,
        "principal",
        reference,
        Some(actor),
        fact,
    )?;
    Ok(())
}

fn edit_group_in(
    c: &Connection,
    actor: &PrincipalId,
    current: &PrincipalGroupInfo,
    name: Option<&str>,
    members: Option<BTreeSet<String>>,
    key: Option<change::Key>,
) -> Result<u64> {
    let domain = &current.domain_handle;
    let handle = &current.principal_handle;
    let name = name.filter(|name| *name != current.name);
    let members = members.filter(|members| !members.iter().eq(current.members.iter()));
    if name.is_none() && members.is_none() {
        if key.is_some() {
            record_group_fact(
                c,
                actor,
                &current.reference,
                "principal.group.unchanged",
                serde_json::json!({"domain":domain,"principal":handle,"rev":current.rev}),
                key,
            )?;
        }
        return Ok(current.rev);
    }
    let next = current
        .rev
        .checked_add(1)
        .ok_or(Error::Limit("group revision exhausted"))?;
    let at = now();
    if let Some(name) = name {
        db(c.execute(
            "UPDATE domain_principals
             SET display_json=json_object('name',?1),updated_at=?2
             WHERE domain_id=?3 AND principal_handle=?4 AND kind='group' AND status='active'",
            params![name, at, domain, handle],
        ))?;
    }
    if let Some(members) = &members {
        replace_members(c, domain, handle, members, next, at)?;
    }
    let changed = db(c.execute(
        "UPDATE principal_groups SET rev=?1
         WHERE domain_id=?2 AND principal_handle=?3 AND rev=?4 AND deleted_at IS NULL",
        params![next, domain, handle, current.rev],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict("stale group revision"));
    }
    record_group_fact(
        c,
        actor,
        &current.reference,
        "principal.group.changed",
        serde_json::json!({
            "domain":domain,"principal":handle,"rev":next,
            "name_changed":name.is_some(),"members_changed":members.is_some()
        }),
        key,
    )?;
    if members.is_some() {
        crate::event_source::emit_changed(
            c,
            &current.reference,
            actor,
            &serde_json::json!({"aspect":"members","rev":next}),
        )?;
    }
    Ok(next)
}

fn delete_group_in(
    c: &Connection,
    actor: &PrincipalId,
    current: &PrincipalGroupInfo,
    key: Option<change::Key>,
) -> Result<u64> {
    let domain = &current.domain_handle;
    let handle = &current.principal_handle;
    if has_current_reference(c, domain, handle)? {
        return Err(Error::Conflict(
            "group principal still has current authority references",
        ));
    }
    let next = current
        .rev
        .checked_add(1)
        .ok_or(Error::Limit("group revision exhausted"))?;
    let at = now();
    replace_members(c, domain, handle, &BTreeSet::new(), next, at)?;
    let changed = db(c.execute(
        "UPDATE principal_groups SET rev=?1,deleted_at=?2
         WHERE domain_id=?3 AND principal_handle=?4 AND rev=?5 AND deleted_at IS NULL",
        params![next, at, domain, handle, current.rev],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict("stale group revision"));
    }
    db(c.execute(
        "UPDATE domain_principals SET status='deleted',updated_at=?1
         WHERE domain_id=?2 AND principal_handle=?3 AND kind='group' AND status='active'",
        params![at, domain, handle],
    ))?;
    record_group_fact(
        c,
        actor,
        &current.reference,
        "principal.group.deleted",
        serde_json::json!({"domain":domain,"principal":handle,"rev":next}),
        key,
    )?;
    Ok(next)
}

/// One manageable group, without materializing or disclosing its roster.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PrincipalGroupSummary {
    #[serde(rename = "ref")]
    pub reference: String,
    pub name: String,
    pub rev: u64,
}

fn exact_scope(
    c: &Connection,
    actor: &PrincipalId,
    domain: &str,
) -> Result<(DomainMembership, String)> {
    crate::validate_agent_handle_component(domain)
        .map_err(|_| Error::Denied("invalid Domain handle"))?;
    let user = actor_user(c, actor)?;
    Ok((resources::exact_domain(c, &user, domain)?, user))
}

fn authorized_group(
    c: &Connection,
    membership: &DomainMembership,
    user: &str,
    handle: &str,
) -> Result<PrincipalGroupInfo> {
    can_manage_group(c, user, membership, handle)?;
    let group = group_row(c, &membership.id, handle)?;
    if group.status != "active" {
        return Err(Error::Denied("group unavailable or not permitted"));
    }
    Ok(group)
}

/// Presentation only. Never return a partial audience or expand a group
/// on the strength of an Agent grant. Domain membership gates the observer,
/// not the users who may read the Agent.
pub(crate) fn active_viewer_count(
    c: &Connection,
    actor: &PrincipalId,
    domain: &str,
    principals: BTreeSet<(String, String)>,
    ceiling: Option<&str>,
) -> Result<usize> {
    let (membership, user) = exact_scope(c, actor, domain)?;
    let mut viewers = BTreeSet::new();
    let mut remaining = MAX_AUDIENCE_MEMBERS;
    for (kind, handle) in principals {
        match kind.as_str() {
            "user" => {
                viewers.insert(handle);
            }
            "group" => {
                let group = authorized_group(c, &membership, &user, &handle)?;
                remaining = remaining
                    .checked_sub(group.members.len())
                    .ok_or(Error::Limit("Agent audience expansion exceeds bound"))?;
                viewers.extend(group.members);
            }
            _ => return Err(Error::Storage("invalid Agent audience principal kind")),
        }
    }
    let mut count = 0;
    for viewer in viewers {
        if ceiling.is_none_or(|allowed| allowed == viewer)
            && active_reader_epoch(c, domain, &viewer)?.is_some()
        {
            count += 1;
        }
    }
    Ok(count)
}

fn principal_info(domain: &str, row: &rusqlite::Row<'_>) -> rusqlite::Result<DomainPrincipalInfo> {
    let handle: String = row.get(0)?;
    Ok(DomainPrincipalInfo {
        reference: canonical_ref(domain, &handle),
        domain_handle: domain.to_owned(),
        principal_handle: handle,
        kind: row.get(1)?,
        status: row.get(2)?,
        display_name: row.get(3)?,
    })
}

fn principal_row(c: &Connection, domain: &str, handle: &str) -> Result<DomainPrincipalInfo> {
    let mut query = db(c.prepare_cached(
        "SELECT principal_handle,kind,status,CASE kind
            WHEN 'group' THEN COALESCE(json_extract(display_json,'$.name'),principal_handle)
            ELSE principal_handle END
         FROM domain_principals WHERE domain_id=?1 AND principal_handle=?2",
    ))?;
    db(query
        .query_row(params![domain, handle], |row| principal_info(domain, row))
        .optional())?
    .ok_or(Error::Denied("principal unavailable"))
}

fn active_principal(c: &Connection, domain: &str, handle: &str) -> Result<DomainPrincipalInfo> {
    let info = principal_row(c, domain, handle)?;
    if info.status != "active" {
        return Err(Error::Denied("principal unavailable"));
    }
    Ok(info)
}

fn page_anchor(
    c: &Connection,
    domain: &str,
    reference: &PrincipalRef,
) -> Result<DomainPrincipalInfo> {
    let (scope, handle) = principal_coordinates(reference.as_str())?;
    if scope != domain {
        return Err(Error::Denied("principal outside selected Domain"));
    }
    active_principal(c, domain, handle)
}

fn principal_page(
    c: &Connection,
    domain: &str,
    after: Option<&PrincipalRef>,
    limit: usize,
) -> Result<Vec<DomainPrincipalInfo>> {
    let cursor = after
        .map(|reference| page_anchor(c, domain, reference))
        .transpose()?;
    let start = cursor.as_ref().map_or(("", ""), |item| {
        (item.kind.as_str(), item.principal_handle.as_str())
    });
    let mut query = db(c.prepare_cached(
        "SELECT principal_handle,kind,status,CASE kind
            WHEN 'group' THEN COALESCE(json_extract(display_json,'$.name'),principal_handle)
            ELSE principal_handle END
         FROM domain_principals WHERE domain_id=?1 AND status='active'
           AND (kind,principal_handle)>(?2,?3)
         ORDER BY kind,principal_handle LIMIT ?4",
    ))?;
    let rows = db(
        query.query_map(params![domain, start.0, start.1, limit], |row| {
            principal_info(domain, row)
        }),
    )?;
    db(rows.collect())
}

fn group_page(
    c: &Connection,
    domain: &DomainMembership,
    user: &str,
    after: Option<&PrincipalRef>,
    limit: usize,
) -> Result<Vec<PrincipalGroupSummary>> {
    let cursor = after
        .map(|reference| page_anchor(c, &domain.id, reference))
        .transpose()?;
    let start = match &cursor {
        Some(item) if item.kind != "group" => {
            return Err(Error::Denied("group unavailable or not permitted"))
        }
        Some(item) => {
            can_manage_group(c, user, domain, &item.principal_handle)?;
            item.principal_handle.as_str()
        }
        None => "",
    };
    let mut query = db(c.prepare_cached(
        "SELECT p.principal_handle,json_extract(p.display_json,'$.name'),g.rev
         FROM domain_principals p JOIN principal_groups g USING(domain_id,principal_handle)
         WHERE p.domain_id=?1 AND p.kind='group' AND p.status='active'
           AND g.deleted_at IS NULL AND (?2 OR g.owner_user_id=?3)
           AND p.principal_handle>?4
         ORDER BY p.principal_handle LIMIT ?5",
    ))?;
    let rows = db(query.query_map(
        params![domain.id, domain.admin, user, start, limit],
        |row| {
            Ok(PrincipalGroupSummary {
                reference: canonical_ref(&domain.id, &row.get::<_, String>(0)?),
                name: row.get(1)?,
                rev: row.get(2)?,
            })
        },
    ))?;
    db(rows.collect())
}

fn require_page_limit(limit: usize) -> Result<()> {
    if !(1..=MAX_GROUP_LIST).contains(&limit) {
        return Err(Error::Limit("invalid Principal list limit"));
    }
    Ok(())
}

impl SessionStore {
    /// Active metadata in one exact Domain, ordered by immutable kind and handle.
    pub fn principal_list<'a>(
        &self,
        caller: impl Into<resources::MetadataCaller<'a>>,
        domain: &str,
        after: Option<&PrincipalRef>,
        limit: usize,
    ) -> Result<Vec<DomainPrincipalInfo>> {
        require_page_limit(limit)?;
        caller.into().read(self, |tx, actor| {
            exact_scope(tx, actor, domain)?;
            principal_page(tx, domain, after, limit)
        })
    }

    /// Active Principal metadata only, never group membership.
    pub fn principal_get<'a>(
        &self,
        caller: impl Into<resources::MetadataCaller<'a>>,
        reference: &PrincipalRef,
    ) -> Result<DomainPrincipalInfo> {
        let (domain, handle) = principal_coordinates(reference.as_str())?;
        caller.into().read(self, |tx, actor| {
            exact_scope(tx, actor, domain)?;
            active_principal(tx, domain, handle)
        })
    }

    /// Recheck exact active Principal metadata without reading display data or a roster.
    pub fn require_principal_metadata_view<'a>(
        &self,
        caller: impl Into<resources::MetadataCaller<'a>>,
        reference: &PrincipalRef,
    ) -> Result<()> {
        let (domain, handle) = principal_coordinates(reference.as_str())?;
        caller.into().read(self, |tx, actor| {
            exact_scope(tx, actor, domain)?;
            let mut query = db(tx.prepare_cached(
                "SELECT EXISTS(SELECT 1 FROM domain_principals
                 WHERE domain_id=?1 AND principal_handle=?2 AND status='active')",
            ))?;
            let active: bool = db(query.query_row(params![domain, handle], |row| row.get(0)))?;
            if !active {
                return Err(Error::Denied("principal unavailable"));
            }
            Ok(())
        })
    }

    /// Owner/admin summaries in stable handle order. Names are mutable.
    pub fn group_list<'a>(
        &self,
        caller: impl Into<resources::MetadataCaller<'a>>,
        domain: &str,
        after: Option<&PrincipalRef>,
        limit: usize,
    ) -> Result<Vec<PrincipalGroupSummary>> {
        require_page_limit(limit)?;
        caller.into().read(self, |tx, actor| {
            let (membership, user) = exact_scope(tx, actor, domain)?;
            group_page(tx, &membership, &user, after, limit)
        })
    }

    /// Exact roster, with current management authority checked in the same snapshot.
    pub fn group_get<'a>(
        &self,
        caller: impl Into<resources::MetadataCaller<'a>>,
        reference: &PrincipalRef,
    ) -> Result<PrincipalGroupInfo> {
        let (domain, handle) = principal_coordinates(reference.as_str())?;
        caller.into().read(self, |tx, actor| {
            let (membership, user) = exact_scope(tx, actor, domain)?;
            authorized_group(tx, &membership, &user, handle)
        })
    }

    pub fn domain_principal(
        &self,
        actor: &PrincipalId,
        domain_selector: Option<&str>,
        handle: &str,
    ) -> Result<DomainPrincipalInfo> {
        crate::validate_agent_handle_component(handle)?;
        self.read_agent_snapshot(|tx| {
            let (domain, _) = principal_scope(tx, actor, domain_selector)?;
            principal_row(tx, &domain.id, handle)
        })
    }

    pub fn domain_principals(
        &self,
        actor: &PrincipalId,
        domain_selector: Option<&str>,
    ) -> Result<Vec<DomainPrincipalInfo>> {
        self.read_agent_snapshot(|tx| {
            let (domain, _) = principal_scope(tx, actor, domain_selector)?;
            let items = principal_page(tx, &domain.id, None, MAX_GROUP_LIST + 1)?;
            if items.len() > MAX_GROUP_LIST {
                return Err(Error::Limit("principal list exceeds supported bound"));
            }
            Ok(items)
        })
    }

    /// One-shot local adapter for authentication principals, without replay identity.
    pub fn create_principal_group(
        &self,
        actor: &PrincipalId,
        domain_selector: Option<&str>,
        name: &str,
        members: &[PrincipalId],
    ) -> Result<PrincipalGroupInfo> {
        label(name, 128)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if domain_selector.is_none() {
            resources::bootstrap_first_domain(&tx, actor)?;
        }
        let (domain, owner) = principal_scope(&tx, actor, domain_selector)?;
        let handle = create_group_in(
            &tx,
            actor,
            &domain,
            &owner,
            name,
            || {
                ensure_user_principal(&tx, &domain.id, &owner)?;
                normalized_members(&tx, &domain.id, members)
            },
            None,
        )?;
        let group = group_row(&tx, &domain.id, &handle)?;
        db(tx.commit())?;
        Ok(group)
    }

    pub fn principal_group(
        &self,
        actor: &PrincipalId,
        domain_selector: Option<&str>,
        handle: &str,
    ) -> Result<PrincipalGroupInfo> {
        crate::validate_agent_handle_component(handle)?;
        self.read_agent_snapshot(|tx| {
            let (domain, user) = principal_scope(tx, actor, domain_selector)?;
            can_manage_group(tx, &user, &domain, handle)?;
            group_row(tx, &domain.id, handle)
        })
    }

    pub fn principal_groups(
        &self,
        actor: &PrincipalId,
        domain_selector: Option<&str>,
    ) -> Result<Vec<PrincipalGroupInfo>> {
        self.read_agent_snapshot(|tx| {
            let (domain, user) = principal_scope(tx, actor, domain_selector)?;
            let mut items = group_page(tx, &domain, &user, None, MAX_GROUP_LIST + 1)?;
            if items.len() > MAX_GROUP_LIST {
                return Err(Error::Limit("group list exceeds supported bound"));
            }
            // The original one-shot adapter orders by display name, then handle.
            items.sort_by(|a, b| a.name.cmp(&b.name));
            items
                .iter()
                .map(|item| {
                    let (_, handle) = principal_coordinates(&item.reference)?;
                    group_row(tx, &domain.id, handle)
                })
                .collect()
        })
    }

    pub fn edit_principal_group(
        &self,
        actor: &PrincipalId,
        domain_selector: Option<&str>,
        handle: &str,
        name: Option<&str>,
        members: Option<&[PrincipalId]>,
        expected_rev: u64,
    ) -> Result<PrincipalGroupInfo> {
        if let Some(name) = name {
            label(name, 128)?;
        }
        crate::validate_agent_handle_component(handle)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (domain, user) = principal_scope(&tx, actor, domain_selector)?;
        let current = group_for_write(&tx, &domain, &user, handle, expected_rev)?;
        let members = members
            .map(|m| normalized_members(&tx, &domain.id, m))
            .transpose()?;
        let next = edit_group_in(&tx, actor, &current, name, members, None)?;
        if next == current.rev {
            db(tx.commit())?;
            return Ok(current);
        }
        let updated = group_row(&tx, &domain.id, handle)?;
        self.commit_and_wake(tx)?;
        Ok(updated)
    }

    /// Compatibility adapter for the five legacy collaboration permissions.
    /// Canonical ACL mutation/disclosure semantics live in `agent_access_set`.
    pub fn set_agent_group_collaboration_access(
        &self,
        requestor: &PrincipalId,
        session: &str,
        branch: &str,
        group_handle: &str,
        permissions: crate::SessionParticipationPermissions,
        expected_rev: u64,
    ) -> Result<u64> {
        let permissions = permissions.validate()?;
        crate::validate_agent_handle_component(group_handle)?;
        let domain: String = {
            let connection = self.connection()?;
            let branch = crate::branch_in(&connection, session, branch)?;
            db(connection.query_row(
                "SELECT domain_handle FROM agent_state_current
                 WHERE session_id=?1 AND branch_id=?2",
                params![session, branch.id],
                |row| row.get(0),
            ))?
        };
        let principal_ref = canonical_ref(&domain, group_handle);
        self.agent_access_set(
            requestor,
            session,
            branch,
            &principal_ref,
            Some(permissions.into()),
            expected_rev,
        )
    }

    pub fn delete_principal_group(
        &self,
        actor: &PrincipalId,
        domain_selector: Option<&str>,
        handle: &str,
        expected_rev: u64,
    ) -> Result<u64> {
        crate::validate_agent_handle_component(handle)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (domain, user) = principal_scope(&tx, actor, domain_selector)?;
        let current = group_for_write(&tx, &domain, &user, handle, expected_rev)?;
        let next = delete_group_in(&tx, actor, &current, None)?;
        self.commit_and_wake(tx)?;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SessionBinding;
    use std::path::PathBuf;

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
    fn principal_pages_follow_current_authority_and_immutable_handles() {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("internal:fixture:pages-owner").unwrap();
        let reader = PrincipalId::new("internal:fixture:pages-reader").unwrap();
        let domain = store.default_domain(&owner).unwrap().id;
        let user = store.known_user(&owner).unwrap().user_id;
        let principal = PrincipalRef::new(canonical_ref(&domain, &user)).unwrap();
        let domain_ref = principal.domain_ref();
        assert!(store.domain_list(&reader, None, 1).is_err());
        assert!(store.domain_get(&reader, domain_ref).is_err());
        assert!(store.principal_list(&reader, &domain, None, 1).is_err());
        assert!(store.principal_get(&reader, &principal).is_err());
        assert!(store.known_user(&reader).is_err());

        for name in ["A", "B"] {
            store
                .create_principal_group(&owner, Some(&domain), name, &[])
                .unwrap();
        }
        let all = store.group_list(&owner, &domain, None, 2).unwrap();
        let first = PrincipalRef::new(all[0].reference.clone()).unwrap();
        let group = store.group_get(&owner, &first).unwrap();
        store
            .edit_principal_group(
                &owner,
                Some(&domain),
                &group.principal_handle,
                Some("Z"),
                None,
                group.rev,
            )
            .unwrap();
        assert_eq!(
            store.group_list(&owner, &domain, Some(&first), 1).unwrap(),
            all[1..]
        );
        let page = store
            .principal_list(&owner, &domain, Some(&first), 2)
            .unwrap();
        assert_eq!(page[0].reference, all[1].reference);
        assert_eq!(page[1], store.principal_get(&owner, &principal).unwrap());
        assert!(store.group_get(&owner, &principal).is_err());
        assert!(store
            .group_list(&owner, &domain, Some(&principal), 1)
            .is_err());
        assert!(store.principal_list(&owner, &domain, None, 0).is_err());
        assert!(store.group_list(&owner, &domain, None, 257).is_err());

        // A different, accessible Domain named after the first cannot replace it.
        let other = store.create_domain(&owner, &domain, None).unwrap();
        let first_page = store.domain_list(&owner, None, 1).unwrap();
        let cursor = &first_page[0].canonical_ref;
        let second_page = store.domain_list(&owner, Some(cursor), 1).unwrap();
        assert_eq!(second_page.len(), 1);
        assert!(cursor < &second_page[0].canonical_ref);
        assert_eq!(store.domain_get(&owner, cursor).unwrap(), first_page[0]);
        assert!(store.domain_list(&owner, None, 257).is_err());
        assert!(store.domain_get(&owner, principal.as_str()).is_err());

        let projects = store
            .project_list_for(&owner, Some(&principal), None, 2)
            .unwrap();
        assert_eq!(projects.len(), 1);
        let project = &projects[0].canonical_ref;
        assert_eq!(store.project_get(&owner, project).unwrap(), projects[0]);
        let other_scope = PrincipalRef::new(canonical_ref(&other.id, &user)).unwrap();
        assert!(store
            .project_list_for(&owner, Some(&other_scope), Some(project), 1)
            .is_err());
        assert!(store
            .principal_list(&owner, &other.id, Some(&principal), 1)
            .is_err());
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE domain_memberships SET status='revoked' WHERE domain_id=?1 AND user_id=?2",
                params![domain, user],
            )
            .unwrap();
        assert_eq!(
            store
                .domain_principal(&owner, Some(&domain), &user)
                .unwrap()
                .domain_handle,
            other.id
        );
        assert!(store.domain_get(&owner, domain_ref).is_err());
        assert!(store.domain_list(&owner, Some(domain_ref), 1).is_err());
        let available = store.domain_list(&owner, None, 2).unwrap();
        assert_eq!(available.len(), 1);
        assert_eq!(available[0].canonical_ref, other_scope.domain_ref());
        assert!(store.project_get(&owner, project).is_err());
        assert!(store
            .project_list_for(&owner, Some(&principal), None, 1)
            .is_err());
        assert!(store.principal_get(&owner, &principal).is_err());
        assert!(store.principal_list(&owner, &domain, None, 1).is_err());
        assert!(store.group_list(&owner, &domain, Some(&first), 1).is_err());
    }

    #[test]
    fn group_membership_is_revisioned_and_does_not_touch_agent_rev() {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("internal:fixture:group-owner").unwrap();
        let bob = PrincipalId::new("internal:fixture:group-bob").unwrap();
        let carol = PrincipalId::new("internal:fixture:group-carol").unwrap();
        let (session, branch) = store.create(&owner, "Agent", binding()).unwrap();
        let domain = store.default_domain(&owner).unwrap();
        let agent_rev = store
            .agent_public_revision(&owner, &session.id, &branch.id)
            .unwrap();

        let group = store
            .create_principal_group(
                &owner,
                Some(&domain.id),
                "Reviewers",
                std::slice::from_ref(&bob),
            )
            .unwrap();
        assert_eq!(group.rev, 1);
        assert_eq!(group.members.len(), 1);
        let principals = store.domain_principals(&owner, Some(&domain.id)).unwrap();
        assert!(principals.iter().any(|principal| {
            principal.principal_handle == group.principal_handle
                && principal.kind == "group"
                && principal.display_name == "Reviewers"
        }));
        assert!(principals.iter().any(|principal| {
            principal.kind == "user" && group.members.contains(&principal.principal_handle)
        }));

        use crate::{
            event_read::tests::{agent_changes, page},
            EventReadAfter,
        };
        let target = store
            .branch_agent_snapshot(&owner, &session.id, &branch.id)
            .unwrap();
        let cursor = agent_changes(&store, &owner, &target.canonical_ref, EventReadAfter::Now).next;
        let agent_rev = store
            .set_agent_group_collaboration_access(
                &owner,
                &session.id,
                &branch.id,
                &group.principal_handle,
                crate::SessionParticipationPermissions::VIEW_ONLY,
                agent_rev,
            )
            .unwrap();
        let inspect =
            |who: &PrincipalId| store.agent_access_with_audience(who, &target.canonical_ref);
        let initial = inspect(&owner).unwrap();
        assert_eq!(initial.audience.principals, 2);
        assert_eq!(initial.audience.active_viewers, Some(2));
        assert!(matches!(inspect(&bob), Err(Error::Denied(_))));
        let subject =
            aw_tools::event_subject::EventSubject::from_resource_ref(&group.reference, "changed")
                .unwrap();
        let read = |after| store.events_read_page(&bob, subject.as_str(), after, 8);
        // Group membership and Agent View grant neither Domain metadata nor a roster.
        assert!(matches!(read(EventReadAfter::Now), Err(Error::Denied(_))));
        store
            .connection()
            .unwrap()
            .execute(
                "INSERT INTO domain_memberships(domain_id,user_id,role,status,joined_at)
             VALUES (?1,?2,'viewer','active',?3)",
                params![domain.id, group.members[0], now()],
            )
            .unwrap();
        assert!(matches!(
            store.principal_group(&bob, Some(&domain.id), &group.principal_handle),
            Err(Error::Denied(_))
        ));
        let reference = PrincipalRef::new(group.reference.clone()).unwrap();
        assert_eq!(store.principal_get(&bob, &reference).unwrap().kind, "group");
        assert!(store
            .group_list(&bob, &domain.id, None, 1)
            .unwrap()
            .is_empty());
        assert!(store
            .group_list(&bob, &domain.id, Some(&reference), 1)
            .is_err());
        assert!(store.group_get(&bob, &reference).is_err());
        let start = EventReadAfter::Checkpoint(page(read(EventReadAfter::Now).unwrap()).next);
        let edit = |rev, name, users: &[PrincipalId]| {
            store.edit_principal_group(
                &owner,
                Some(&domain.id),
                &group.principal_handle,
                name,
                Some(users),
                rev,
            )
        };
        let renamed = edit(
            group.rev,
            Some("Runtime reviewers"),
            std::slice::from_ref(&bob),
        )
        .unwrap();
        let users = [bob.clone(), carol];
        assert!(matches!(
            edit(group.rev, None, &users),
            Err(Error::Conflict(_))
        ));
        let edited = edit(renamed.rev, Some("Operators"), &users).unwrap();
        assert_eq!(edited.rev, 3);
        assert_eq!(edit(edited.rev, None, &users).unwrap(), edited);
        let changes = page(read(start.clone()).unwrap());
        assert_eq!(changes.events.len(), 1);
        let event = &changes.events[0];
        assert_eq!(event.subject, subject.as_str());
        assert_eq!(event.event_rev, 1);
        assert_eq!(
            event.data,
            Some(serde_json::json!({"aspect":"members","rev":3}))
        );
        assert_eq!(event.actor, None);
        let expanded = inspect(&owner).unwrap();
        assert_eq!(
            expanded.access, initial.access,
            "no ACL or owner generation change"
        );
        assert_eq!(expanded.audience.active_viewers, Some(3));
        assert_eq!(edited.members.len(), 2);
        assert_eq!(
            store
                .agent_public_revision(&owner, &session.id, &branch.id)
                .unwrap(),
            agent_rev,
            "group membership cannot fan out Agent revision"
        );

        let events = agent_changes(
            &store,
            &owner,
            &target.canonical_ref,
            EventReadAfter::Checkpoint(cursor),
        );
        assert_eq!(events.events.len(), 1, "membership must not fan out");
        assert_eq!(
            events.events[0].data,
            Some(serde_json::json!({"aspect":"access"}))
        );
        // Bob is a Domain viewer and Agent manager, not a roster manager.
        // His direct and group paths count only once for the group owner.
        let direct = store
            .agent_access_set_ref(
                &owner,
                &target.canonical_ref,
                &canonical_ref(&domain.id, &group.members[0]),
                Some(crate::AgentPermissions::ALL),
                agent_rev,
            )
            .unwrap();
        let visible = inspect(&owner).unwrap();
        assert_eq!(visible.audience.principals, 3);
        assert_eq!(visible.audience.active_viewers, Some(3));
        let limited = inspect(&bob).unwrap();
        assert_eq!(limited.access.entries, visible.access.entries);
        assert_eq!(limited.audience.active_viewers, None);
        assert!(store.group_get(&bob, &reference).is_err());

        // A manager of this Agent still isn't a roster manager. An exact
        // replacement may only name active, already registered users.
        let members: Vec<PrincipalRef> = edited.member_refs().map(|r| r.parse().unwrap()).collect();
        let replace = |actor: &PrincipalId, id: &str, rev, members: &[PrincipalRef]| {
            store.group_change_keyed(
                actor,
                None,
                id,
                GroupChange::Edit {
                    reference: &reference,
                    rev,
                    name: None,
                    members: Some(members),
                },
            )
        };
        assert!(matches!(
            replace(&bob, "members", edited.rev, &[]),
            Err(Error::Denied(_))
        ));
        let noop = replace(&owner, "same", edited.rev, &members)
            .unwrap()
            .unwrap();
        assert_eq!(noop.rev, edited.rev);
        assert!(matches!(
            replace(&owner, "same", edited.rev, &[]),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.group_change_keyed(
                &owner,
                None,
                "delete",
                GroupChange::Delete {
                    reference: &reference,
                    rev: edited.rev,
                }
            ),
            Err(Error::Conflict(_))
        ));

        // Suspension removes an effective viewer without editing either grant.
        {
            let c = store.connection().unwrap();
            let carol = user_for_principal(&c, &users[1]).unwrap().unwrap();
            c.execute(
                "UPDATE users SET status='suspended',security_epoch=security_epoch+1 WHERE user_id=?1",
                [carol],
            ).unwrap();
        }
        assert_eq!(inspect(&owner).unwrap().audience.active_viewers, Some(2));
        assert_eq!(inspect(&bob).unwrap(), limited);
        assert!(matches!(
            replace(&owner, "fresh", edited.rev, &members),
            Err(Error::Denied(_))
        ));
        assert_eq!(
            replace(&owner, "same", edited.rev, &members).unwrap(),
            Some(noop)
        );

        // Domain admin can replace the set. Withdrawing the last path to
        // the bound origin hides even the fresh reply, but commits exactly once.
        let without_direct = store
            .agent_access_set_ref(
                &owner,
                &target.canonical_ref,
                &canonical_ref(&domain.id, &group.members[0]),
                None,
                direct.rev,
            )
            .unwrap();
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE domain_memberships SET role='admin' WHERE domain_id=?1 AND user_id=?2",
                params![domain.id, group.members[0]],
            )
            .unwrap();
        let clear = || {
            store.group_change_keyed(
                &bob,
                Some((&target.canonical_ref).into()),
                "clear",
                GroupChange::Edit {
                    reference: &reference,
                    rev: edited.rev,
                    name: None,
                    members: Some(&[]),
                },
            )
        };
        assert_eq!(clear().unwrap(), None);
        assert_eq!(clear().unwrap(), None);
        let empty = store.group_get(&bob, &reference).unwrap();
        assert_eq!(empty.rev, 4);
        assert!(empty.members.is_empty());
        let changes = page(read(start.clone()).unwrap());
        assert_eq!(changes.events.len(), 2);
        assert_eq!(changes.events[1].event_rev, 2);
        assert_eq!(
            changes.events[1].data,
            Some(serde_json::json!({"aspect":"members","rev":4}))
        );
        assert_eq!(inspect(&owner).unwrap().access.rev, without_direct.rev);
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE domain_memberships SET status='revoked' WHERE domain_id=?1 AND user_id=?2",
                params![domain.id, group.members[0]],
            )
            .unwrap();
        assert!(page(read(start).unwrap()).events.is_empty());
        store
            .agent_access_set_ref(
                &owner,
                &target.canonical_ref,
                &group.reference,
                None,
                without_direct.rev,
            )
            .unwrap();

        let deleted = store
            .delete_principal_group(&owner, Some(&domain.id), &group.principal_handle, empty.rev)
            .unwrap();
        assert_eq!(deleted, 5);
        assert!(store
            .principal_group(&owner, Some(&domain.id), &group.principal_handle)
            .is_err());
    }

    #[test]
    fn group_create_replays_the_original_principal_under_current_disclosure() {
        let dir = crate::harness_binding::tests::PrivateTemp::new();
        let store = SessionStore::open(&dir.0).unwrap();
        let owner = PrincipalId::new("internal:fixture:group-owner").unwrap();
        let bob = PrincipalId::new("internal:fixture:group-bob").unwrap();
        let domain = store.default_domain(&owner).unwrap().id;
        let user = store.known_user(&owner).unwrap().user_id;
        let member = |user: &str| PrincipalRef::new(canonical_ref(&domain, user)).unwrap();
        let mut members = [
            member(&user),
            member(&store.current_user(&bob).unwrap().user_id),
        ];
        let exact = |store: &SessionStore, actor: &PrincipalId, refs: &[PrincipalRef]| {
            store.group_change_keyed(
                actor,
                None,
                "create",
                GroupChange::Create {
                    domain: &domain,
                    name: "Team",
                    members: refs,
                },
            )
        };
        // Bob has a known user ID but no Principal in this Domain. Only
        // the original compatibility path below can register him.
        assert!(matches!(
            exact(&store, &owner, &members),
            Err(Error::Denied(_))
        ));
        assert!(store.principal_get(&owner, &members[1]).is_err());
        let created = store
            .group_create_host(&owner, &domain, "Team", &members, "create")
            .unwrap()
            .unwrap();
        drop(store);

        let store = SessionStore::open(&dir.0).unwrap();
        let owner = crate::stable_user_principal(&user).unwrap();
        members.reverse();
        let retry = |refs: &[PrincipalRef]| {
            store.group_create_host(&owner, &domain, "Team", refs, "create")
        };
        assert_eq!(retry(&members).unwrap().as_ref(), Some(&created));
        assert!(matches!(retry(&members[..1]), Err(Error::Conflict(_))));
        assert!(matches!(
            store.group_create_host(
                &owner,
                &domain,
                "Nested",
                std::slice::from_ref(&created),
                "other"
            ),
            Err(Error::Denied(_))
        ));
        // Being listed as a member does not provision Domain or roster access.
        assert!(matches!(
            store.principal_groups(&bob, Some(&domain)),
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            store.create_principal_group(&bob, None, "Implicit owner", &[]),
            Err(Error::Denied(_))
        ));
        let groups = store.principal_groups(&owner, Some(&domain)).unwrap();
        assert_eq!(groups.len(), 1);
        let group = &groups[0];
        assert_eq!(group.reference, created.as_str());
        assert_eq!(group.members.len(), 2);

        let original = exact(&store, &owner, &members).unwrap().unwrap();
        assert_eq!(original.reference, created);
        assert_eq!(original.rev, 1);
        let change = |refs: &[PrincipalRef], rev| {
            store.group_change_keyed(
                &owner,
                None,
                "edit",
                GroupChange::Edit {
                    reference: &created,
                    name: Some("Operators"),
                    members: Some(refs),
                    rev,
                },
            )
        };
        assert!(matches!(
            change(std::slice::from_ref(&created), 1),
            Err(Error::Denied(_))
        ));
        let wrong = PrincipalRef::new(canonical_ref("other", &user)).unwrap();
        assert!(matches!(change(&[wrong], 1), Err(Error::Denied(_))));
        assert!(matches!(change(&[], 2), Err(Error::Conflict(_))));
        let edited = change(&members[..1], 1).unwrap().unwrap();
        assert_eq!(edited.rev, 2);
        assert_eq!(
            change(&[members[0].clone(), members[0].clone()], 1).unwrap(),
            Some(edited.clone())
        );
        let roster = store.group_get(&owner, &created).unwrap();
        assert_eq!(roster.name, "Operators");
        assert_eq!(roster.members.len(), 1);
        let delete = || {
            store.group_change_keyed(
                &owner,
                None,
                "delete",
                GroupChange::Delete {
                    reference: &created,
                    rev: 2,
                },
            )
        };
        let deleted = delete().unwrap().unwrap();
        assert_eq!(deleted.rev, 3);
        assert_eq!(delete().unwrap(), Some(deleted));
        assert_eq!(change(&members[..1], 1).unwrap(), Some(edited));
        assert!(store.group_get(&owner, &created).is_err());
        assert!(store
            .group_list(&owner, &domain, Some(&created), 1)
            .is_err());
        assert!(store
            .principal_list(&owner, &domain, Some(&created), 1)
            .is_err());
        assert_eq!(retry(&members).unwrap().as_ref(), Some(&created));
        assert!(store
            .principal_groups(&owner, Some(&domain))
            .unwrap()
            .is_empty());
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE domain_memberships SET status='revoked' WHERE domain_id=?1 AND user_id=?2",
                params![domain, user],
            )
            .unwrap();
        assert!(matches!(
            store.default_domain(&owner),
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            store.domain_principals(&owner, Some(&domain)),
            Err(Error::Denied(_))
        ));
        assert_eq!(retry(&members).unwrap(), None);
        assert_eq!(change(&members[..1], 1).unwrap(), None);
        assert_eq!(delete().unwrap(), None);
        assert!(matches!(
            store.group_create_host(&owner, &domain, "Team", &members, "fresh"),
            Err(Error::Denied(_))
        ));
    }

    #[test]
    fn v38_to_v39_backfills_domain_user_principals_without_changing_handles() {
        let mut connection = Connection::open_in_memory().unwrap();
        let owner = PrincipalId::new("internal:fixture:v39-owner").unwrap();
        let member = PrincipalId::new("internal:fixture:v39-member").unwrap();
        let ids = crate::seed_v1_session(&mut connection, &owner, &binding());
        crate::initialize_through(&mut connection, 38).unwrap();
        let owner_user = user_for_principal(&connection, &owner).unwrap().unwrap();
        let member_user = ensure_user_for_principal(&connection, &member).unwrap();
        let domain: String = connection
            .query_row(
                "SELECT domain_handle FROM agent_state_current WHERE session_id=?1 AND branch_id=?2",
                params![ids.session, ids.branch],
                |r| r.get(0),
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO agent_acl_current(session_id,branch_id,principal_kind,principal_handle,
                    can_view,can_contribute,can_submit,can_control,can_derive,can_share,can_manage,
                    grant_rev,granted_by_handle,updated_at) VALUES(?1,?2,'user',?3,1,0,0,0,0,0,0,1,?4,1)",
                params![ids.session, ids.branch, member_user, owner_user],
            )
            .unwrap();

        crate::migrate_domain_principals(&mut connection).unwrap();
        assert_eq!(
            connection
                .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            39
        );
        for handle in [owner_user, member_user] {
            let kind: String = connection
                .query_row(
                    "SELECT kind FROM domain_principals
                     WHERE domain_id=?1 AND principal_handle=?2",
                    params![domain, handle],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(kind, "user");
        }
    }
}
