//! Canonical, replay-safe group operations. The original group fact is the receipt.

use super::*;
use crate::AgentStateOrigin;

/// Complete replacement, not a membership delta. All refs belong to one exact Domain.
#[derive(Clone, Copy)]
pub enum GroupChange<'a> {
    Create {
        domain: &'a str,
        name: &'a str,
        members: &'a [PrincipalRef],
    },
    Edit {
        reference: &'a PrincipalRef,
        rev: u64,
        name: Option<&'a str>,
        members: Option<&'a [PrincipalRef]>,
    },
    Delete {
        reference: &'a PrincipalRef,
        rev: u64,
    },
}

/// Original committed revision, not a current snapshot or permission to read the roster.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GroupRevision {
    #[serde(rename = "ref")]
    pub reference: PrincipalRef,
    pub rev: u64,
}

pub(super) struct Key {
    pub(super) event: String,
    pub(super) fingerprint: String,
}

fn member_set(members: &[PrincipalRef]) -> Result<BTreeSet<&PrincipalRef>> {
    if members.len() > MAX_GROUP_MEMBERS {
        return Err(Error::Limit("group member bound exceeded"));
    }
    Ok(members.iter().collect())
}

fn resolve_members(
    c: &Connection,
    domain: &str,
    members: &BTreeSet<&PrincipalRef>,
    lookup: PrincipalLookup,
) -> Result<BTreeSet<String>> {
    members
        .iter()
        .map(|member| {
            let (scope, handle) = principal_coordinates(member.as_str())?;
            if lookup == PrincipalLookup::RegisterKnownUser {
                resolve_principal_ref(c, domain, member.as_str(), lookup)?;
            }
            // Check even when the supplied set would be a no-op.
            if scope != domain || active_reader_epoch(c, domain, handle)?.is_none() {
                return Err(Error::Denied("group members must resolve to active users"));
            }
            Ok(handle.to_owned())
        })
        .collect()
}

impl GroupChange<'_> {
    fn domain(&self) -> Result<&str> {
        match self {
            Self::Create { domain, .. } => {
                crate::validate_agent_handle_component(domain)
                    .map_err(|_| Error::Denied("invalid Domain handle"))?;
                Ok(domain)
            }
            Self::Edit { reference, .. } | Self::Delete { reference, .. } => {
                Ok(principal_coordinates(reference.as_str())?.0)
            }
        }
    }

    fn key(
        &self,
        user: &str,
        id: &str,
        origin: Option<&str>,
        members: &Option<BTreeSet<&PrincipalRef>>,
    ) -> Result<Key> {
        // Keep the original unbound create encoding, including set semantics.
        let (operation, namespace, digest) = match self {
            Self::Create { domain, name, .. } => {
                let args = (domain, name, members.as_ref().expect("create member set"));
                let salt = b"aw-group-create-semantics-v1\0";
                let digest = match origin {
                    None => durability::request_digest(salt, &args)?,
                    Some(origin) => durability::request_digest(salt, &(origin, args))?,
                };
                (
                    "group-create",
                    b"aw-group-create-request-v1\0".as_slice(),
                    digest,
                )
            }
            Self::Edit {
                reference,
                name,
                rev,
                ..
            } => (
                "group-edit",
                b"aw-group-edit-request-v1\0".as_slice(),
                durability::request_digest(
                    b"aw-group-edit-semantics-v1\0",
                    &(origin, reference, rev, name, members),
                )?,
            ),
            Self::Delete { reference, rev } => (
                "group-delete",
                b"aw-group-delete-request-v1\0".as_slice(),
                durability::request_digest(
                    b"aw-group-delete-semantics-v1\0",
                    &(origin, reference, rev),
                )?,
            ),
        };
        Ok(Key {
            event: durability::request_event_id(operation, namespace, user, id)?,
            fingerprint: format!("{digest:x}"),
        })
    }

    fn prior(&self, c: &Connection, key: &Key) -> Result<Option<GroupRevision>> {
        let prior: Option<(String, String, String, String, u64)> = db(c
            .query_row(
                "SELECT kind,entity_id,json_extract(payload_json,'$.principal'),
                    json_extract(payload_json,'$.fingerprint'),json_extract(payload_json,'$.rev')
             FROM commit_log WHERE event_id=?1 AND entity_type='principal'",
                [&key.event],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .optional())?;
        let Some((kind, target, handle, fingerprint, rev)) = prior else {
            return Ok(None);
        };
        if fingerprint != key.fingerprint {
            return Err(Error::Conflict(
                "group request ID reused with different semantics",
            ));
        }
        let valid = match self {
            Self::Create { .. } => kind == "principal.group.created" && rev == 1,
            Self::Edit {
                reference,
                rev: before,
                ..
            } => {
                target == reference.as_str()
                    && ((kind == "principal.group.changed" && before.checked_add(1) == Some(rev))
                        || (kind == "principal.group.unchanged" && rev == *before))
            }
            Self::Delete {
                reference,
                rev: before,
            } => {
                target == reference.as_str()
                    && kind == "principal.group.deleted"
                    && before.checked_add(1) == Some(rev)
            }
        };
        if !valid || rev == 0 || target != canonical_ref(self.domain()?, &handle) {
            return Err(Error::Storage("group receipt target or revision changed"));
        }
        let reference =
            PrincipalRef::new(target).map_err(|_| Error::Storage("invalid group receipt"))?;
        Ok(Some(GroupRevision { reference, rev }))
    }

    fn disclose(
        &self,
        c: &Connection,
        actor: &PrincipalId,
        origin: Option<AgentStateOrigin<'_>>,
        receipt: GroupRevision,
    ) -> Result<Option<GroupRevision>> {
        let check = || -> Result<()> {
            if let Some(origin) = origin {
                crate::agent_owner::view_for_ref(c, actor, origin.reference)?;
            }
            let (domain, handle) = principal_coordinates(receipt.reference.as_str())?;
            let (membership, user) = exact_scope(c, actor, domain)?;
            if !matches!(self, Self::Create { .. }) {
                // A deleted group's owner is retained, but its roster is not readable.
                require_group_manager(c, &user, &membership, handle, true)?;
            }
            Ok(())
        };
        match check() {
            Ok(()) => Ok(Some(receipt)),
            Err(Error::Denied(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }
}

impl SessionStore {
    /// Compatibility host: preserve the original create identity and known-user registration.
    pub fn group_create_host(
        &self,
        actor: &PrincipalId,
        domain: &str,
        name: &str,
        members: &[PrincipalRef],
        request_id: &str,
    ) -> Result<Option<PrincipalRef>> {
        self.change_group(
            actor,
            None,
            request_id,
            GroupChange::Create {
                domain,
                name,
                members,
            },
            PrincipalLookup::RegisterKnownUser,
        )
        .map(|result| result.map(|r| r.reference))
    }

    /// Exact authenticated changes without enrollment. Bind the original Agent for
    /// live calls. None acknowledges a committed operation without disclosing it.
    pub fn group_change_keyed(
        &self,
        actor: &PrincipalId,
        origin: Option<AgentStateOrigin<'_>>,
        request_id: &str,
        change: GroupChange<'_>,
    ) -> Result<Option<GroupRevision>> {
        self.change_group(actor, origin, request_id, change, PrincipalLookup::Existing)
    }

    fn change_group(
        &self,
        actor: &PrincipalId,
        origin: Option<AgentStateOrigin<'_>>,
        request_id: &str,
        change: GroupChange<'_>,
        lookup: PrincipalLookup,
    ) -> Result<Option<GroupRevision>> {
        label(request_id, 256)?;
        let domain = change.domain()?;
        let members = match change {
            GroupChange::Create { name, members, .. } => {
                label(name, 128)?;
                Some(member_set(members)?)
            }
            GroupChange::Edit { name, members, .. } => {
                if let Some(name) = name {
                    label(name, 128)?;
                }
                if name.is_none() && members.is_none() {
                    return Err(Error::Denied("group edit requires a name or member set"));
                }
                members.map(member_set).transpose()?
            }
            GroupChange::Delete { .. } => None,
        };
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = actor_user(&tx, actor)?;
        let key = change.key(&user, request_id, origin.map(|o| o.reference), &members)?;
        if let Some(prior) = change.prior(&tx, &key)? {
            return change.disclose(&tx, actor, origin, prior);
        }
        if let Some(origin) = origin {
            origin.authorize_in(&tx, actor)?;
        }
        let membership = resources::exact_domain(&tx, &user, domain)?;
        let (receipt, wake) = match change {
            GroupChange::Create { name, .. } => {
                let handle = create_group_in(
                    &tx,
                    actor,
                    &membership,
                    &user,
                    name,
                    || {
                        match lookup {
                            PrincipalLookup::RegisterKnownUser => {
                                ensure_user_principal(&tx, domain, &user)?
                            }
                            PrincipalLookup::Existing
                                if active_reader_epoch(&tx, domain, &user)?.is_none() =>
                            {
                                return Err(Error::Denied("group owner principal unavailable"));
                            }
                            PrincipalLookup::Existing => {}
                        }
                        resolve_members(
                            &tx,
                            domain,
                            members.as_ref().expect("create member set"),
                            lookup,
                        )
                    },
                    Some(key),
                )?;
                let reference = PrincipalRef::new(canonical_ref(domain, &handle))
                    .map_err(|_| Error::Storage("invalid group principal"))?;
                (GroupRevision { reference, rev: 1 }, false)
            }
            GroupChange::Edit {
                reference,
                rev,
                name,
                ..
            } => {
                let (_, handle) = principal_coordinates(reference.as_str())?;
                let current = group_for_write(&tx, &membership, &user, handle, rev)?;
                let members = members
                    .as_ref()
                    .map(|m| resolve_members(&tx, domain, m, lookup))
                    .transpose()?;
                let next = edit_group_in(&tx, actor, &current, name, members, Some(key))?;
                (
                    GroupRevision {
                        reference: reference.clone(),
                        rev: next,
                    },
                    next != rev,
                )
            }
            GroupChange::Delete { reference, rev } => {
                let (_, handle) = principal_coordinates(reference.as_str())?;
                let current = group_for_write(&tx, &membership, &user, handle, rev)?;
                let next = delete_group_in(&tx, actor, &current, Some(key))?;
                (
                    GroupRevision {
                        reference: reference.clone(),
                        rev: next,
                    },
                    true,
                )
            }
        };
        // Replacing a membership can withdraw origin View in this transaction.
        let visible = change.disclose(&tx, actor, origin, receipt);
        if wake {
            self.commit_and_wake(tx)?;
        } else {
            db(tx.commit())?;
        }
        visible
    }
}
