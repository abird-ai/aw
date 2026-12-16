//! Immutable membership fact, written only with the original host send. It is
//! not a run registration, pinned revision, outcome, or permission to dispatch.
//!
//! At most 256 requested slots and 8192 total audit rows per involved session.
//! New members leave room for a locator, a stamp and four Queue facts (Pending,
//! Claimed, Accepted and Settled), in addition to the transitions already owed
//! in those sessions. Other audit writes (e.g. edits or Turn activity) can exhaust
//! the read span; refuse the snapshot then, never report an absent member.

use super::{
    authorized_origin_in, authorized_target_ref, hash_parts, locator_in, operation_request_id,
    send_receipt::queue_endpoints_in, settled_trial::require_audit_room, AgentSendStart,
    HostOperation, HostOperationKind,
};
use crate::{
    actor_queue, agent_owner, audit_with_security_metadata, db, store_scope::StoreScope,
    ActorQueueView, SessionStore,
};
use aw_agent_core::{Error, PrincipalId, Result};
use aw_control::{
    experiments::{
        paired_send_key, paired_slot_key, Arm, Digest, ExperimentRef, ExperimentSpec,
        MAX_PAIRED_SLOTS,
    },
    OperationKey,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[cfg(test)]
mod tests;

const ACTION: &str = "actor.host.paired_member.v1";

/// A member and its current original Queue view (never an experiment outcome).
#[derive(Clone, PartialEq, Eq)]
pub struct PairedMember {
    pub(super) scope: StoreScope,
    pub case_index: u16,
    pub arm: Arm,
    pub repetition: u8,
    pub spec_digest: Digest,
    pub send_key: OperationKey,
    pub agent_ref: String,
    pub submission: ActorQueueView,
}

impl std::fmt::Debug for PairedMember {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairedMember")
            .field("case_index", &self.case_index)
            .field("arm", &self.arm)
            .field("repetition", &self.repetition)
            .field("spec_digest", &self.spec_digest)
            .field("send_key", &self.send_key)
            .field("agent_ref", &self.agent_ref)
            .field("submission", &self.submission)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Slot {
    case_index: u16,
    arm: Arm,
    repetition: u8,
}

#[derive(PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stamp {
    group_id: String,
    spec_digest: Digest,
    case_count: u16,
    repetitions: u8,
    slot: Slot,
    request_id: String,
}

struct Scope<'a> {
    store: &'a StoreScope,
    user: &'a str,
    session: &'a str,
    branch: &'a str,
    run: &'a ExperimentRef,
}

impl Scope<'_> {
    fn group_id(&self) -> String {
        // Deliberately independent of spec. The first admitted member establishes
        // its digest; another specification cannot start a parallel group.
        hash_parts(
            b"aw.host.paired.group.v1\0",
            &[
                self.user.as_bytes(),
                self.session.as_bytes(),
                self.branch.as_bytes(),
                self.run.key.as_str().as_bytes(),
            ],
        )
    }

    // Caller holds one authorized read snapshot or the original write transaction.
    fn members_in(&self, c: &Connection) -> Result<Vec<(Stamp, OperationKey)>> {
        require_audit_room(c, self.session, 0)?;
        let group = self.group_id();
        let mut stmt = db(c.prepare(
            "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2
             AND json_extract(data_json,'$.group_id')=?3 ORDER BY seq LIMIT ?4",
        ))?;
        let mut rows = db(stmt.query(params![self.session, ACTION, group, MAX_PAIRED_SLOTS + 1]))?;
        let mut members: Vec<(Stamp, OperationKey)> = Vec::new();
        let mut slots = BTreeSet::new();
        let mut requests = BTreeSet::new();
        while let Some(row) = db(rows.next())? {
            if members.len() >= MAX_PAIRED_SLOTS as usize {
                return Err(Error::Limit("paired membership exceeds slot capacity"));
            }
            let stamp: Stamp = crate::decode(&db(row.get::<_, String>(0))?)?;
            let slot = stamp.slot;
            if stamp.group_id != group
                || u32::from(stamp.case_count) * u32::from(stamp.repetitions) * 2 > MAX_PAIRED_SLOTS
                || !(1..=32).contains(&stamp.repetitions)
                || slot.case_index >= stamp.case_count
                || slot.repetition >= stamp.repetitions
                || members.first().is_some_and(|(first, _)| {
                    stamp.spec_digest != first.spec_digest
                        || stamp.case_count != first.case_count
                        || stamp.repetitions != first.repetitions
                })
                || !slots.insert((slot.case_index, slot.arm == Arm::Candidate, slot.repetition))
                || !requests.insert(stamp.request_id.clone())
            {
                return Err(Error::Storage("invalid retained paired group or slot"));
            }
            let key = paired_slot_key(
                self.run,
                &stamp.spec_digest,
                slot.case_index,
                slot.arm,
                slot.repetition,
            )
            .map_err(|_| Error::Storage("invalid retained paired slot identity"))?;
            if key == self.run.key
                || operation_request_id(self.user, self.session, self.branch, key.as_str())?
                    != stamp.request_id
            {
                return Err(Error::Storage(
                    "paired slot differs from its original send identity",
                ));
            }
            members.push((stamp, key));
        }
        Ok(members)
    }

    fn materialize(
        &self,
        c: &Connection,
        caller: &PrincipalId,
        stamp: Stamp,
        key: OperationKey,
    ) -> Result<PairedMember> {
        let loc = locator_in(c, self.session, &stamp.request_id)?
            .ok_or(Error::Storage("paired member lost original send locator"))?;
        if loc.kind != HostOperationKind::Send
            || loc.caller_user != self.user
            || loc.origin_branch != self.branch
            || (loc.target_session == self.session && loc.target_branch == self.branch)
        {
            return Err(Error::Storage("paired member locator scope mismatch"));
        }
        let agent_ref = authorized_target_ref(c, caller, &loc)?;
        require_audit_room(c, &loc.target_session, 0)?;
        let (_, latest, _, _) = queue_endpoints_in(c, &loc)?;
        Ok(PairedMember {
            scope: self.store.clone(),
            case_index: stamp.slot.case_index,
            arm: stamp.slot.arm,
            repetition: stamp.slot.repetition,
            spec_digest: stamp.spec_digest,
            send_key: key,
            agent_ref,
            submission: (&latest).into(),
        })
    }
}

// Only validated identity/shape survives preflight, not the raw spec.
pub(super) struct PreparedMembership {
    store: StoreScope,
    run: ExperimentRef,
    spec_digest: Digest,
    case_count: u16,
    repetitions: u8,
    slot: Slot,
}

impl PreparedMembership {
    fn scope<'a>(&'a self, op: &'a HostOperation) -> Scope<'a> {
        Scope {
            store: &self.store,
            user: &op.locator.caller_user,
            session: &op.origin_session,
            branch: &op.locator.origin_branch,
            run: &self.run,
        }
    }

    // Independently re-derive the slot and its scoped request ID before replay
    // or new custody, including inside the writer transaction.
    fn require_key(&self, op: &HostOperation) -> Result<()> {
        let slot = self.slot;
        let key = paired_slot_key(
            &self.run,
            &self.spec_digest,
            slot.case_index,
            slot.arm,
            slot.repetition,
        )
        .map_err(|_| Error::Protocol("invalid paired slot identity"))?;
        let scope = self.scope(op);
        if operation_request_id(scope.user, scope.session, scope.branch, key.as_str())?
            != op.locator.request_id
        {
            return Err(Error::Conflict(
                "paired slot and send request identities disagree",
            ));
        }
        Ok(())
    }

    // This check is reached before *every* paired replay, including the race
    // path inside actor_queue_enqueue_inner's IMMEDIATE transaction. A locator
    // alone is never enough, even when its send fingerprint is identical.
    pub(super) fn replay_in(
        &self,
        c: &Connection,
        op: &HostOperation,
    ) -> Result<Option<ActorQueueView>> {
        if self.store != StoreScope::load(c)? {
            return Err(Error::Conflict(
                "paired preparation belongs to another Store generation",
            ));
        }
        let scope = self.scope(op);
        let loc = &op.locator;
        let origin = agent_owner::key_for_ref(c, self.run.origin.as_str())?;
        if (origin.0.as_str(), origin.1.as_str()) != (scope.session, scope.branch)
            || (loc.target_session == scope.session && loc.target_branch == scope.branch)
        {
            return Err(Error::Conflict("invalid paired origin or trial target"));
        }
        self.require_key(op)?;
        let members = scope.members_in(c)?;
        if members.first().is_some_and(|(first, _)| {
            first.spec_digest != self.spec_digest
                || first.case_count != self.case_count
                || first.repetitions != self.repetitions
        }) {
            return Err(Error::Conflict(
                "paired group already established with different spec",
            ));
        }
        let retained = members.iter().find(|(m, _)| m.slot == self.slot);
        match (op.exists_in(c)?, retained) {
            (true, Some((m, _))) if m.request_id == loc.request_id => {
                require_audit_room(c, &loc.target_session, 0)?;
                let (_, latest, _, _) = queue_endpoints_in(c, loc)?;
                Ok(Some((&latest).into()))
            }
            (true, _) => Err(Error::Conflict("existing send is not this paired member")),
            (false, Some(_)) => Err(Error::Storage("paired member lacks its original locator")),
            (false, None) => {
                if loc.target_session == scope.session {
                    reserve_member_room(c, scope.session, 6)?;
                } else {
                    reserve_member_room(c, scope.session, 2)?;
                    reserve_member_room(c, &loc.target_session, 4)?;
                }
                Ok(None)
            }
        }
    }

    pub(super) fn record_in(&self, c: &Connection, op: &HostOperation) -> Result<()> {
        let stamp = Stamp {
            group_id: self.scope(op).group_id(),
            spec_digest: self.spec_digest.clone(),
            case_count: self.case_count,
            repetitions: self.repetitions,
            slot: self.slot,
            request_id: op.locator.request_id.clone(),
        };
        audit_with_security_metadata(
            c,
            &op.origin_session,
            &op.caller,
            ACTION,
            serde_json::to_value(stamp)
                .map_err(|_| Error::Storage("cannot encode paired member"))?,
            Some(serde_json::json!({})),
        )
    }
}

fn reserve_member_room(c: &Connection, session: &str, new_rows: u16) -> Result<()> {
    require_audit_room(c, session, new_rows)?; // bound the session before scanning Queue
    let owed = actor_queue::future_facts(&actor_queue::events(c, session)?);
    let total = u16::try_from(owed + usize::from(new_rows))
        .map_err(|_| Error::Limit("paired audit capacity exhausted"))?;
    require_audit_room(c, session, total)
}

impl SessionStore {
    fn require_paired_origin(&self, origin: &str, run: &ExperimentRef) -> Result<()> {
        if self.directory().is_none() {
            return Err(Error::Unavailable(
                "paired membership requires a persistent Store",
            ));
        }
        if run.origin.as_str() != origin {
            return Err(Error::Conflict(
                "paired group differs from requested origin",
            ));
        }
        Ok(())
    }

    /// Preflight the original direct send, not a separate trial submission.
    #[allow(clippy::too_many_arguments)]
    pub fn paired_send_prepare<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        target: &str,
        text: &str,
        run: &ExperimentRef,
        spec: &ExperimentSpec,
        case_index: u16,
        arm: Arm,
        repetition: u8,
    ) -> Result<AgentSendStart> {
        let origin = origin.into();
        self.require_paired_origin(origin.reference, run)?;
        if origin.reference == target {
            return Err(Error::Conflict(
                "paired send requires a distinct trial target",
            ));
        }
        let send_key = paired_send_key(run, spec, case_index, arm, repetition)
            .map_err(|_| Error::Protocol("invalid paired send specification or slot"))?;
        if send_key == run.key {
            return Err(Error::Conflict("paired slot reuses group key"));
        }
        let membership = |c: &Connection| {
            Ok(Some(Box::new(PreparedMembership {
                store: StoreScope::load(c)?,
                run: run.clone(),
                spec_digest: spec
                    .digest()
                    .map_err(|_| Error::Protocol("invalid paired specification"))?,
                case_count: spec.case_count,
                repetitions: spec.repetitions,
                slot: Slot {
                    case_index,
                    arm,
                    repetition,
                },
            })))
        };
        self.send_prepare(
            caller,
            origin,
            target,
            send_key.as_str(),
            text,
            None,
            None,
            membership,
        )
    }

    /// Snapshot of all admitted members in original acceptance order. Refuse
    /// the entire projection if any target or its custody is unavailable.
    pub fn paired_members(
        &self,
        caller: &PrincipalId,
        origin: &str,
        run: &ExperimentRef,
    ) -> Result<Vec<PairedMember>> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let members = self.paired_snapshot_in(&tx, caller, origin, run, None)?;
        db(tx.commit())?;
        Ok(members)
    }

    /// As above, but require target visibility only for the specified slot.
    pub fn paired_member(
        &self,
        caller: &PrincipalId,
        origin: &str,
        run: &ExperimentRef,
        case_index: u16,
        arm: Arm,
        repetition: u8,
    ) -> Result<Option<PairedMember>> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let member =
            self.paired_member_in(&tx, caller, origin, run, case_index, arm, repetition)?;
        db(tx.commit())?;
        Ok(member)
    }

    /// Join a slot with its other original owners inside the caller's snapshot.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paired_member_in(
        &self,
        c: &Connection,
        caller: &PrincipalId,
        origin: &str,
        run: &ExperimentRef,
        case_index: u16,
        arm: Arm,
        repetition: u8,
    ) -> Result<Option<PairedMember>> {
        Ok(self
            .paired_snapshot_in(
                c,
                caller,
                origin,
                run,
                Some(Slot {
                    case_index,
                    arm,
                    repetition,
                }),
            )?
            .pop())
    }

    fn paired_snapshot_in(
        &self,
        c: &Connection,
        caller: &PrincipalId,
        origin: &str,
        run: &ExperimentRef,
        selected: Option<Slot>,
    ) -> Result<Vec<PairedMember>> {
        self.require_paired_origin(origin, run)?;
        if c.is_autocommit() {
            return Err(Error::Storage("paired lookup requires a Store transaction"));
        }
        let (session, branch, user) = authorized_origin_in(c, caller, origin)?;
        let scope = Scope {
            store: &StoreScope::load(c)?,
            session: &session,
            branch: &branch,
            user: &user,
            run,
        };
        scope
            .members_in(c)?
            .into_iter()
            .filter(|(stamp, _)| selected.is_none_or(|slot| slot == stamp.slot))
            .map(|(stamp, key)| scope.materialize(c, caller, stamp, key))
            .collect()
    }
}
