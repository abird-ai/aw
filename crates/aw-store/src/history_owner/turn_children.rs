//! Exact Turn ownership for the finite-child pager. Call in the pager's read
//! transaction; this is a disclosure check, not a grant or a continuation.

use super::*;

pub(super) enum MemberOrigin {
    Local(Option<String>), // running prompt has no immutable result yet
    Legacy(String),
    Sealed { session: String, node: String },
}

pub(super) struct TurnMember {
    pub(super) origin: MemberOrigin,
    pub(super) scope: [u8; 32],
}

impl TurnMember {
    fn children(self) -> (bool, [u8; 32]) {
        (matches!(self.origin, MemberOrigin::Local(_)), self.scope)
    }
}

/// Local execution or proven inherited membership, with the current disclosure
/// generation. An inherited Turn has no local edges or cursor, but even that
/// empty answer needs the same generation at final verification.
pub(crate) fn turn_children_origin(
    connection: &Connection,
    viewer: &PrincipalId,
    agent: agent_owner::AgentKey<'_>,
    turn_id: u64,
    checkpoint: &dyn Fn() -> Result<()>,
) -> Result<(bool, [u8; 32])> {
    turn_member_in(connection, viewer, agent, turn_id, checkpoint).map(TurnMember::children)
}

pub(super) fn turn_member_in(
    connection: &Connection,
    viewer: &PrincipalId,
    agent: agent_owner::AgentKey<'_>,
    turn_id: u64,
    checkpoint: &dyn Fn() -> Result<()>,
) -> Result<TurnMember> {
    let (session, branch) = (agent.session, agent.branch);
    agent_owner::authorize_permission(
        connection,
        viewer,
        agent,
        agent_owner::AgentPermission::View,
    )?;
    if turn_id == 0 || turn_id > i64::MAX as u64 {
        return Err(Error::Denied("Turn unavailable"));
    }
    checkpoint()?;
    let sealed = sealed_prefix_member(
        connection,
        viewer,
        agent,
        turn_id,
        crate::MAX_SESSION_NODES,
        checkpoint,
    )?;
    checkpoint()?;

    // UNIQUE(session_id, turn_id), including retries. In a legacy Session
    // fork another branch may own this ordinal; its existence proves neither
    // local ownership nor membership in the requested branch's history.
    let run: Option<(String, String, String, String, Option<String>)> = db(connection
        .query_row(
            "SELECT branch_id,id,status,prompt_node,final_node FROM runs
             WHERE session_id=?1 AND turn_id=?2",
            params![session, turn_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional())?;
    let Some((origin, run, status, prompt, result)) = run else {
        return sealed.ok_or(Error::Denied("Turn unavailable"));
    };
    let local = origin == branch;
    let origin_view = if !local {
        let mut shared = false;
        if let Some(node) = result.as_deref() {
            // Only compare opaque node IDs until membership is established.
            shared = branch_contains_node(connection, agent, node)?;
        }
        if !shared {
            return sealed.ok_or(Error::Denied("Turn unavailable"));
        }
        Some(
            agent_owner::authorize_permission(
                connection,
                viewer,
                agent_owner::AgentKey::new(session, &origin),
                agent_owner::AgentPermission::View,
            )?
            .access_generation,
        )
    } else {
        None
    };
    // Same original-node disclosure gate as turn_observation::turn_in. An
    // Agent grant is not a substitute for access to derived/private context.
    let node = result.as_deref().unwrap_or(&prompt);
    context::authorize_node(connection, session, node, viewer)?;
    if sealed.is_some() {
        return Err(Error::Storage(
            "Turn ordinal occurs in both sealed and Session history",
        ));
    }
    let proven: bool = match (status.as_str(), result.as_deref()) {
        ("running", None) if local => db(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM branches b JOIN nodes n ON n.id=b.head
             WHERE b.id=?1 AND b.session_id=?2 AND b.active_run=?3 AND b.head=?4
               AND n.session_id=b.session_id AND n.kind='prompt' AND json_extract(n.payload,'$.turn_id')=?5)",
            params![branch, session, run, prompt, turn_id], |r| r.get(0),
        ))?,
        ("running", _) | (_, None) => false,
        (_, Some(node)) => db(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM nodes WHERE session_id=?1 AND id=?2
             AND kind='turn' AND parent_id=?3 AND json_extract(payload,'$.id')=?4)",
            params![session, node, prompt, turn_id], |r| r.get(0),
        ))?,
    };
    if !proven {
        return Err(Error::Denied("Turn lacks an exact prompt or result"));
    }
    if let Some(view) = origin_view {
        let mut hash = Sha256::new();
        hash.update(b"aw-legacy-turn-prefix-v1\0");
        hash.update(view);
        hash.update(context::observation_generation(
            connection,
            viewer,
            session,
            Some(node),
        )?);
        hash.update(node.as_bytes());
        let scope = hash.finalize().into();
        Ok(TurnMember {
            origin: MemberOrigin::Legacy(result.ok_or(Error::Denied("missing legacy result"))?),
            scope,
        })
    } else {
        let scope = context::observation_generation(connection, viewer, session, Some(node))?;
        Ok(TurnMember {
            origin: MemberOrigin::Local(result),
            scope,
        })
    }
}

pub(super) fn sealed_prefix_member(
    connection: &Connection,
    viewer: &PrincipalId,
    agent: agent_owner::AgentKey<'_>,
    turn_id: u64,
    mut remaining: usize,
    checkpoint: &dyn Fn() -> Result<()>,
) -> Result<Option<TurnMember>> {
    let Some(prefix) = inherited_prefix(connection, agent, checkpoint)? else {
        return Ok(None);
    };
    let base = &prefix.base;
    // Only an exclusion fence: the immutable boundary cannot contain a Turn
    // at/after its next ordinal. This never proves *existence* or execution;
    // the caller still needs the original run and node. Do not use the live
    // Session allocator or apply a prefix grant to an independent local run.
    if turn_id >= base.next_turn {
        return Ok(None);
    }
    let witness = authorize_prefix(connection, viewer, agent, &prefix, checkpoint)?;
    let mut found = None;
    for span in inherited_span_chain_checked(connection, &base.id, checkpoint)? {
        checkpoint()?;
        if let Some((session, node)) = span_turn_member(connection, &span, turn_id, &mut remaining)?
        {
            if found.is_some() {
                return Err(Error::Storage(
                    "Turn ordinal occurs in multiple inherited spans",
                ));
            }
            found = Some(MemberOrigin::Sealed { session, node });
        }
    }
    let Some(origin) = found else { return Ok(None) };
    checkpoint()?;
    Ok(Some(TurnMember {
        origin,
        scope: prefix_generation(connection, &prefix, witness)?,
    }))
}

pub(super) fn prefix_generation(
    connection: &Connection,
    prefix: &InheritedPrefix,
    witness: (Sha256, String, String),
) -> Result<[u8; 32]> {
    let base = &prefix.base;
    let domain = &prefix.domain;
    let (mut hash, grant, user) = witness;
    for part in [&base.id, &base.manifest_digest, &grant, &user] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    // A direct immutable grant needs no group witness. Otherwise pin a live
    // path through THIS HistoryGrant, not group membership in the Agent ACL.
    if !grant_covers(connection, &grant, "user", &user)? {
        let (group, rev): (String, u64) = db(connection.query_row(
            "SELECT g.principal_handle,g.rev FROM history_grant_principals h
             JOIN principal_groups g ON g.domain_id=?2 AND g.principal_handle=h.principal_handle
             JOIN domain_principals p ON p.domain_id=g.domain_id AND p.principal_handle=g.principal_handle
             JOIN principal_group_members m ON m.domain_id=g.domain_id AND m.group_handle=g.principal_handle
             WHERE h.grant_id=?1 AND h.principal_kind='group' AND g.deleted_at IS NULL
               AND p.kind='group' AND p.status='active' AND m.member_handle=?3 AND m.state='active'
             ORDER BY g.principal_handle LIMIT 1", params![grant, domain, user], |r| Ok((r.get(0)?, r.get(1)?)),
        ))?;
        hash.update((group.len() as u64).to_be_bytes());
        hash.update(group.as_bytes());
        hash.update(rev.to_be_bytes());
    }
    Ok(hash.finalize().into())
}

pub(super) struct InheritedPrefix {
    pub(super) base: HistoryBaseRef,
    current: String,
    grant: Option<String>,
    domain: String,
}

pub(super) fn inherited_prefix(
    connection: &Connection,
    agent: agent_owner::AgentKey<'_>,
    checkpoint: &dyn Fn() -> Result<()>,
) -> Result<Option<InheritedPrefix>> {
    let (current, grant, domain): (Option<String>, Option<String>, String) = db(connection
        .query_row(
            "SELECT history_base_id,history_grant_id,domain_handle FROM agent_state_current
         WHERE session_id=?1 AND branch_id=?2",
            params![agent.session, agent.branch],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ))?;
    let Some(base) = inherited_base_for_branch_checked(
        connection,
        current.as_deref(),
        agent.session,
        agent.branch,
        checkpoint,
    )?
    else {
        return Ok(None);
    };
    Ok(Some(InheritedPrefix {
        base: base_row(connection, &base)?,
        current: current.ok_or(Error::Storage("missing current history base"))?,
        grant,
        domain,
    }))
}

pub(super) fn authorize_prefix(
    connection: &Connection,
    viewer: &PrincipalId,
    agent: agent_owner::AgentKey<'_>,
    prefix: &InheritedPrefix,
    checkpoint: &dyn Fn() -> Result<()>,
) -> Result<(Sha256, String, String)> {
    let InheritedPrefix {
        current,
        grant,
        domain,
        base,
    } = prefix;
    // Authorize this destination's immutable disclosure, not a read of the
    // source Agent's current history. A group grant follows its membership
    // in the destination Domain; the manifest still gates the actual viewer.
    let reference = agent_owner::canonical_ref(connection, agent)?;
    let grant = grant
        .as_deref()
        .ok_or(Error::Denied("missing HistoryGrant"))?;
    let bound: bool = db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM history_grants g JOIN history_bases b ON b.base_id=g.base_id
         WHERE g.grant_id=?1 AND g.base_id=?2 AND g.destination_agent_ref=?3
           AND g.manifest_digest=b.manifest_digest)",
        params![grant, current, reference],
        |r| r.get(0),
    ))?;
    let user =
        user_for_principal(connection, viewer)?.ok_or(Error::Denied("inactive history viewer"))?;
    if !bound || !grant_covers_reader(connection, grant, domain, &user)? {
        return Err(Error::Denied("inherited Turn outside current HistoryGrant"));
    }
    let mut hash = Sha256::new();
    hash.update(b"aw-sealed-turn-prefix-v1\0");
    if !matches!(
        authorize_manifest_reader_in(
            connection,
            viewer,
            &base.manifest_digest,
            checkpoint,
            Some(&mut hash)
        )?,
        DisclosureAuthorization::Allow { .. }
    ) {
        return Err(Error::Denied("inherited Turn disclosure unavailable"));
    }
    Ok((hash, grant.to_owned(), user))
}

#[cfg(test)]
#[test]
fn turn_children_span_discovery_can_cancel_between_links() {
    use std::cell::Cell;
    let c = Connection::open_in_memory().unwrap();
    c.execute_batch("CREATE TABLE history_bases(base_id TEXT PRIMARY KEY, parent_base_id TEXT, local_span_id TEXT);
        INSERT INTO history_bases VALUES ('first', NULL, 'a'), ('second', 'first', 'b');").unwrap();
    let probes = Cell::new(0);
    let result = inherited_span_chain_checked(&c, "second", &|| {
        probes.set(probes.get() + 1);
        if probes.get() == 2 {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    });
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(probes.get(), 2);
}

// Legacy branch fork: a node reachable through immutable parent links is
// retained history even after a checkpoint. Do not project/read any payloads
// on the source branch, nor assume a sibling's final result was shared.
fn branch_contains_node(
    connection: &Connection,
    agent: agent_owner::AgentKey<'_>,
    node: &str,
) -> Result<bool> {
    let (count, found): (usize, bool) = db(connection.query_row(
        "WITH RECURSIVE path(id) AS (
           SELECT head FROM branches WHERE session_id=?1 AND id=?2
           UNION ALL SELECT n.parent_id FROM path JOIN nodes n ON n.id=path.id
           WHERE n.session_id=?1 AND n.parent_id IS NOT NULL AND n.id<>?3 LIMIT ?4
         ) SELECT count(*), EXISTS(SELECT 1 FROM path WHERE id=?3) FROM path",
        params![
            agent.session,
            agent.branch,
            node,
            crate::MAX_SESSION_NODES + 1
        ],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ))?;
    if count > crate::MAX_SESSION_NODES {
        return Err(Error::Limit("Turn branch ancestry exceeds lookup bound"));
    }
    Ok(found)
}
