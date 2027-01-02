//! AW-P6-9B: bounded, immutable, writer-fenced control-admission facts over
//! SQLite v33. These are authenticated host-side intent/outcome observations,
//! never replay instructions, external-effect receipts or new tool grants.
use crate::{
    actor_admission, audit, branch_in, db, principal_is_session_owner, workspace_writer,
    SessionStore,
};
use aw_agent_core::{Error, PrincipalId, Result};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(super) const ACTION: &str = "actor.control";
const MAX_EVENTS: usize = 8192;
pub(super) const AUDIT: crate::ActorAudit = crate::ActorAudit {
    action: ACTION,
    limit: MAX_EVENTS,
    overflow: "Actor control fact audit needs explicit rotation/review",
    invalid_data: "invalid Control audit data",
};
const MAX_LABEL: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorControlAction {
    CancelTurn,
    FreezeTurn,
    ResumeTurn,
    FreezeActor,
    ResumeActor,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorControlState {
    Prepared,
    Applied,
    Rejected,
    Unknown,
    Inspected,
}
impl ActorControlState {
    pub const fn needs_inspection(self) -> bool {
        matches!(self, Self::Prepared | Self::Unknown)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorControlAdmission {
    pub request_id: String,
    pub input_request_id: String,
    pub session_id: String,
    pub branch_id: String,
    pub writer_epoch: u64,
    pub turn_id: u64,
    pub sender: String,
    pub target: String,
    pub message_id: u64,
    pub action: ActorControlAction,
}
impl ActorControlAdmission {
    pub fn validate(&self) -> Result<()> {
        let token = |s: &str| {
            !s.is_empty()
                && s.len() <= MAX_LABEL
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-:.@".contains(&b))
        };
        if !token(&self.request_id)
            || self.request_id.starts_with("qi_")
            || !token(&self.input_request_id)
            || !token(&self.session_id)
            || !token(&self.branch_id)
            || !token(&self.sender)
            || !token(&self.target)
            || self.request_id == self.input_request_id
            || self.writer_epoch == 0
            || self.turn_id == 0
            || self.message_id == 0
        {
            return Err(Error::Denied("invalid bounded Actor Control admission"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorControlFact {
    pub admission: ActorControlAdmission,
    pub state: ActorControlState,
    pub note: Option<String>,
    /// Exact owner-process incarnation that prepared this action; a new
    /// process after restart may inspect but cannot fabricate Applied.
    pub owner_process_id: Option<String>,
    pub owner_store_generation: Option<u64>,
}
pub(crate) fn events(c: &rusqlite::Connection, session: &str) -> Result<Vec<ActorControlFact>> {
    let mut facts = Vec::new();
    scan_events(c, session, |fact| facts.push(fact))?;
    Ok(facts)
}

pub(super) fn scan_sender_history(
    c: &rusqlite::Connection,
    session: &str,
    history: &mut crate::ActorSenderHistory<'_>,
) -> Result<()> {
    scan_events(c, session, |fact| {
        let admission = &fact.admission;
        history.record(
            &admission.request_id,
            &admission.sender,
            admission.message_id,
        );
    })
}

fn scan_events(
    c: &rusqlite::Connection,
    session: &str,
    visit: impl FnMut(ActorControlFact),
) -> Result<()> {
    AUDIT.scan(c, session, visit)
}

fn current_matching_in(
    c: &rusqlite::Connection,
    session: &str,
    keep: impl Fn(&ActorControlFact) -> bool,
) -> Result<BTreeMap<String, ActorControlFact>> {
    let mut by_id = BTreeMap::new();
    scan_events(c, session, |fact| {
        crate::retain_current_fact(&mut by_id, fact, |f| &f.admission.request_id, &keep);
    })?;
    Ok(by_id)
}

/// A superseded fact cannot keep a layout or Turn fenced. Read the whole
/// bounded audit even when an earlier fact matches.
pub(crate) fn has_current_matching_in(
    c: &rusqlite::Connection,
    session: &str,
    keep: impl Fn(&ActorControlFact) -> bool,
) -> Result<bool> {
    Ok(!current_matching_in(c, session, keep)?.is_empty())
}

pub(crate) fn owner_has_current_matching_in(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    session: &str,
    keep: impl Fn(&ActorControlFact) -> bool,
) -> Result<bool> {
    require_metadata_owner_in(c, actor, session)?;
    has_current_matching_in(c, session, keep)
}

fn require_metadata_owner_in(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    session: &str,
) -> Result<()> {
    if !principal_is_session_owner(c, session, actor)? {
        return Err(Error::Denied("Control audit belongs to Session owner"));
    }
    Ok(())
}

fn latest(events: &[ActorControlFact], id: &str) -> Option<ActorControlFact> {
    events
        .iter()
        .rev()
        .find(|event| event.admission.request_id == id)
        .cloned()
}
fn verify_writer(
    c: &rusqlite::Connection,
    who: &PrincipalId,
    session: &str,
    epoch: u64,
) -> Result<()> {
    if !principal_is_session_owner(c, session, who)? {
        return Err(Error::Denied("Control requires current Session owner"));
    }
    workspace_writer::verify_writer_epoch_for_session(c, session, epoch)?;
    Ok(())
}

fn active_inputs(
    tx: &rusqlite::Connection,
    actor: &PrincipalId,
    admission: &ActorControlAdmission,
) -> Result<Vec<actor_admission::ActorInputFact>> {
    verify_writer(tx, actor, &admission.session_id, admission.writer_epoch)?;
    let branch = branch_in(tx, &admission.session_id, &admission.branch_id)?;
    if branch.id != admission.branch_id {
        return Err(Error::Denied("Control branch identity mismatch"));
    }
    let active: Option<u64> = db(tx
        .query_row(
            "SELECT r.turn_id FROM runs r JOIN branches b ON b.active_run=r.id
             WHERE b.id=?1 AND r.session_id=?2 AND r.branch_id=?1
               AND r.status='running' AND r.produced_from_writer_epoch=?3",
            params![
                admission.branch_id,
                admission.session_id,
                admission.writer_epoch
            ],
            |r| r.get(0),
        )
        .optional())?;
    if active != Some(admission.turn_id) {
        return Err(Error::Conflict(
            "Control requires exact active journaled Turn",
        ));
    }
    let inputs = actor_admission::events(tx, &admission.session_id)?;
    let current = inputs
        .iter()
        .rev()
        .find(|item| item.admission.request_id == admission.input_request_id)
        .ok_or(Error::Denied("Control has no original Actor Input fact"))?;
    if current.state != actor_admission::InputAdmissionState::Dispatching
        || current.admission.turn_id != admission.turn_id
        || current.admission.writer_epoch != admission.writer_epoch
        || current.admission.target != admission.target
        || current.admission.sender != admission.sender
        || current.admission.session_id != admission.session_id
        || current.admission.branch_id != admission.branch_id
        || admission.message_id <= current.admission.message_id
    {
        return Err(Error::Denied(
            "Control cannot target stale/different Actor Input",
        ));
    }
    Ok(inputs)
}

fn append(c: &rusqlite::Connection, actor: &PrincipalId, fact: &ActorControlFact) -> Result<()> {
    audit(
        c,
        &fact.admission.session_id,
        actor,
        ACTION,
        serde_json::to_value(fact)
            .map_err(|_| Error::Storage("cannot serialize control admission"))?,
    )
}
impl SessionStore {
    /// Read-only next sender sequence for one current Actor owner. The caller
    /// still has to pass the returned value through actor_control_prepare,
    /// which performs the final BEGIN IMMEDIATE stale/reuse check before any
    /// Runtime control effect.
    pub fn actor_control_next_message_id(
        &self,
        actor: &PrincipalId,
        session: &str,
        writer_epoch: u64,
        sender: &str,
    ) -> Result<u64> {
        if sender.is_empty()
            || sender.len() > MAX_LABEL
            || !sender
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-:.@".contains(&byte))
        {
            return Err(Error::Denied("invalid Actor Control sender"));
        }
        let c = self.connection()?;
        verify_writer(&c, actor, session, writer_epoch)?;
        crate::actor_queue::sender_sequence_in(&c, session, sender)?
            .checked_add(1)
            .ok_or(Error::Limit("Actor Control sender sequence exhausted"))
    }

    /// Durable *intent* for an ALREADY-ACTIVE exact Actor Turn. This can only
    /// be submitted by the original owner with an active branch/model run and
    /// matching immutable Actor Input Dispatching evidence. RPC must not call
    /// this based on a client-displayed ActorKey or untrusted JSON alone.
    pub fn actor_control_prepare(
        &self,
        actor: &PrincipalId,
        admission: ActorControlAdmission,
    ) -> Result<ActorControlFact> {
        self.actor_control_prepare_at_revision(actor, admission, None)
    }

    /// Optional trusted revision check belongs to the exact Control claim.
    pub fn actor_control_prepare_at_revision(
        &self,
        actor: &PrincipalId,
        admission: ActorControlAdmission,
        expected_revision: Option<u64>,
    ) -> Result<ActorControlFact> {
        match self.actor_control_prepare_inner(
            actor,
            admission,
            None,
            expected_revision,
            MAX_EVENTS,
        )? {
            crate::HostControlStart::Prepared(fact) => Ok(fact),
            crate::HostControlStart::Replay(_) => Err(Error::Storage(
                "ordinary Actor control unexpectedly returned host replay",
            )),
        }
    }

    /// Prepare one host cancellation in the original control transaction.
    /// Only Prepared permits Runtime delivery; a concurrent same-key terminal
    /// replay returns Replay without minting or delivering another control.
    pub fn actor_control_prepare_host(
        &self,
        actor: &PrincipalId,
        prepared: &crate::PreparedAgentCancel,
        admission: ActorControlAdmission,
    ) -> Result<crate::HostControlStart> {
        prepared.operation.require_store(self)?;
        if admission.request_id != prepared.request_id()
            || admission.session_id != prepared.session_id()
            || admission.branch_id != prepared.branch_id()
            || admission.turn_id != prepared.turn_id()
            || !prepared.matches_input(&admission.input_request_id)
            || admission.action != ActorControlAction::CancelTurn
        {
            return Err(Error::Denied(
                "host cancellation differs from its prepared target",
            ));
        }
        let start =
            self.actor_control_prepare_inner(actor, admission, Some(prepared), None, MAX_EVENTS)?;
        if let crate::HostControlStart::Prepared(fact) = &start {
            // The intent is durable. Recheck before handing it to Runtime;
            // never hold SQLite across Hooks or retry an interrupted claim.
            self.read_agent_snapshot(|tx| {
                let admission = &fact.admission;
                prepared.authorize_control_in(tx, admission.writer_epoch)?;
                active_inputs(tx, actor, admission)?;
                if latest(&events(tx, &admission.session_id)?, &admission.request_id).as_ref()
                    != Some(fact)
                {
                    return Err(Error::Conflict("original Control no longer Prepared"));
                }
                Ok(())
            })
            .map_err(|_| {
                Error::Transport("Actor cancellation already claimed; inspect the original key")
            })?;
        }
        Ok(start)
    }

    fn actor_control_prepare_inner(
        &self,
        actor: &PrincipalId,
        admission: ActorControlAdmission,
        host: Option<&crate::PreparedAgentCancel>,
        expected_revision: Option<u64>,
        audit_limit: usize,
    ) -> Result<crate::HostControlStart> {
        admission.validate()?;
        let owner_process = self.process_identity()?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if let Some(host) = host {
            if let Some(receipt) = host.replay_in(&tx)? {
                db(tx.commit())?;
                return Ok(crate::HostControlStart::Replay(receipt));
            }
            host.authorize_control_in(&tx, admission.writer_epoch)?;
        }
        let inputs = active_inputs(&tx, actor, &admission)?;
        if let Some(rev) = expected_revision {
            let key =
                crate::agent_owner::AgentKey::new(&admission.session_id, &admission.branch_id);
            if crate::agent_owner::revision(&tx, key)? != rev {
                return Err(Error::Conflict("stale Agent revision"));
            }
        }
        let prior = events(&tx, &admission.session_id)?;
        if prior
            .iter()
            .any(|old| old.admission.request_id == admission.request_id)
            || inputs
                .iter()
                .any(|old| old.admission.request_id == admission.request_id)
        {
            return Err(Error::Conflict(
                "Control ID already used by Input or Control fact",
            ));
        }
        let queue = crate::actor_queue::sender_history_in(
            &tx,
            &admission.session_id,
            &admission.sender,
            Some(&admission.request_id),
        )?;
        if queue.request_used {
            return Err(Error::Conflict(
                "Control ID already used by Input or Control fact",
            ));
        }
        let mut latest = BTreeMap::new();
        for event in &prior {
            latest.insert(&event.admission.request_id, event.state);
        }
        if latest.values().any(|state| state.needs_inspection()) {
            return Err(Error::Conflict(
                "unsettled Control fact requires inspection",
            ));
        }
        let mut notices =
            crate::ActorSenderHistory::new(&admission.sender, Some(&admission.request_id));
        crate::actor_notice::scan_sender_history(&tx, &admission.session_id, &mut notices)?;
        if notices.request_used || admission.message_id <= notices.last_message_id {
            return Err(Error::Denied(
                "Actor Control ID/sequence was already used by Notify",
            ));
        }
        if admission.message_id <= queue.last_message_id
            || prior.iter().any(|event| {
                event.admission.sender == admission.sender
                    && event.admission.message_id >= admission.message_id
            })
        {
            return Err(Error::Denied(
                "Actor Control source sequence was reused/out of order",
            ));
        }
        // Earlier Controls are terminal. Leave room for Prepared → Unknown → Inspected.
        if prior.len() + 3 > audit_limit {
            return Err(Error::Limit("Actor Control audit capacity exhausted"));
        }
        let fact = ActorControlFact {
            admission,
            state: ActorControlState::Prepared,
            note: None,
            owner_process_id: owner_process.as_ref().map(|p| p.process_id.clone()),
            owner_store_generation: owner_process.as_ref().map(|p| p.store_generation),
        };
        append(&tx, actor, &fact)?;
        if let Some(host) = host {
            host.operation.record_in(&tx)?;
        }
        self.commit_and_wake(tx)?;
        Ok(crate::HostControlStart::Prepared(fact))
    }
    /// Terminal fact for one synchronous authenticated Runtime Control
    /// admission. "Applied" DOES NOT mean provider, tool or OS effect done.
    pub fn actor_control_transition(
        &self,
        actor: &PrincipalId,
        admission: &ActorControlAdmission,
        from: ActorControlState,
        to: ActorControlState,
    ) -> Result<ActorControlFact> {
        admission.validate()?;
        if from != ActorControlState::Prepared
            || !matches!(
                to,
                ActorControlState::Applied
                    | ActorControlState::Rejected
                    | ActorControlState::Unknown
            )
        {
            return Err(Error::Denied("invalid Control fact transition"));
        }
        let owner_process = self.process_identity()?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        verify_writer(&tx, actor, &admission.session_id, admission.writer_epoch)?;
        let previous = latest(&events(&tx, &admission.session_id)?, &admission.request_id)
            .ok_or(Error::Denied("Control has no prepared fact"))?;
        if previous.admission != *admission || previous.state != from {
            return Err(Error::Conflict(
                "Control changed or outcome already recorded",
            ));
        }
        if previous.owner_process_id.as_deref()
            != owner_process.as_ref().map(|p| p.process_id.as_str())
            || previous.owner_store_generation != owner_process.as_ref().map(|p| p.store_generation)
        {
            return Err(Error::Conflict(
                "a restarted owner may inspect Control but cannot claim it was applied",
            ));
        }
        let fact = ActorControlFact {
            admission: admission.clone(),
            state: to,
            note: None,
            owner_process_id: previous.owner_process_id,
            owner_store_generation: previous.owner_store_generation,
        };
        append(&tx, actor, &fact)?;
        if to == ActorControlState::Applied {
            crate::agent_owner::changed(
                &tx,
                crate::agent_owner::AgentKey::new(&admission.session_id, &admission.branch_id),
            )?;
        }
        self.commit_and_wake(tx)?;
        Ok(fact)
    }
    pub fn actor_control_fact(
        &self,
        actor: &PrincipalId,
        session: &str,
        request_id: &str,
    ) -> Result<ActorControlFact> {
        let c = self.connection()?;
        if !principal_is_session_owner(&c, session, actor)? {
            return Err(Error::Denied("Control facts belong to Session owner"));
        }
        latest(&events(&c, session)?, request_id)
            .ok_or(Error::Denied("Actor Control fact not found"))
    }
    /// Bounded, current-state query; does not recover, resend, or grant
    /// control authority. Includes terminal facts for explicit inspection.
    pub fn actor_control_list(
        &self,
        actor: &PrincipalId,
        session: &str,
    ) -> Result<Vec<ActorControlFact>> {
        let c = self.connection()?;
        require_metadata_owner_in(&c, actor, session)?;
        Ok(current_matching_in(&c, session, |_| true)?
            .into_values()
            .collect())
    }
    /// A crashed/stale control never resumes its effect. Explicit inspection
    /// records a new fact, while *independent* paid/effect hazards remain.
    pub fn actor_control_inspect(
        &self,
        actor: &PrincipalId,
        session: &str,
        request_id: &str,
        expected_epoch: u64,
        note: &str,
    ) -> Result<ActorControlFact> {
        if note.trim().is_empty() || note.len() > 4096 || note.chars().any(char::is_control) {
            return Err(Error::Denied(
                "Control inspection requires a printable note",
            ));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        verify_writer(&tx, actor, session, expected_epoch)?;
        let old = latest(&events(&tx, session)?, request_id)
            .ok_or(Error::Denied("no Control fact to inspect"))?;
        if !old.state.needs_inspection() {
            return Err(Error::Conflict("Control fact already terminal"));
        }
        let fact = ActorControlFact {
            admission: old.admission,
            state: ActorControlState::Inspected,
            note: Some(note.to_owned()),
            owner_process_id: old.owner_process_id,
            owner_store_generation: old.owner_store_generation,
        };
        append(&tx, actor, &fact)?;
        self.commit_and_wake(tx)?;
        Ok(fact)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        actor_admission::InputAdmissionState as Input, harness_binding::tests::turn_start,
        HostControlStart, ObservationOutcome, ObservationValue, SnapshotContent,
    };
    use aw_agent_core::TurnJournal;
    use aw_control::TurnJobActivity;

    #[tokio::test]
    async fn control_capacity_keeps_room_for_unknown_and_inspection() -> Result<()> {
        let (store, input) = actor_admission::tests::store();
        let owner = PrincipalId::new("local")?;
        store.actor_input_prepare(&owner, input.clone())?;
        store.actor_input_transition(&owner, &input, Input::Prepared, Input::Accepted)?;
        store.actor_input_transition(&owner, &input, Input::Accepted, Input::Dispatching)?;
        let (_, journal) = store.activate(&owner, &input.session_id, &input.branch_id)?;
        journal.begin(turn_start(&owner).into()).await?;
        let prepare = |seq, limit| {
            store.actor_control_prepare_inner(
                &owner,
                ActorControlAdmission {
                    request_id: format!("cancel-{seq}"),
                    input_request_id: input.request_id.clone(),
                    session_id: input.session_id.clone(),
                    branch_id: input.branch_id.clone(),
                    writer_epoch: input.writer_epoch,
                    turn_id: input.turn_id,
                    sender: input.sender.clone(),
                    target: input.target.clone(),
                    message_id: seq,
                    action: ActorControlAction::CancelTurn,
                },
                None,
                None,
                limit,
            )
        };
        let uncertain = |fact: &ActorControlFact| {
            store.actor_control_transition(
                &owner,
                &fact.admission,
                ActorControlState::Prepared,
                ActorControlState::Unknown,
            )
        };
        let inspect = |id| {
            store.actor_control_inspect(
                &owner,
                &input.session_id,
                id,
                input.writer_epoch,
                "outcome unconfirmed; do not resend",
            )
        };
        let origin = store
            .branch_agent_snapshot(&owner, &input.session_id, &input.branch_id)?
            .canonical_ref;
        let turn = format!("{origin}/t:{}", input.turn_id);
        let activity = || -> Result<Option<TurnJobActivity>> {
            let ObservationOutcome::Snapshot {
                value: ObservationValue::Turn { activity, .. },
                ..
            } = store.observation_read(SnapshotContent::Status, &owner, &origin, &turn, None)?
            else {
                panic!("expected current Turn observation");
            };
            Ok(activity)
        };
        let HostControlStart::Prepared(first) = prepare(2, 5)? else {
            panic!("expected original intent")
        };
        uncertain(&first)?;
        assert_eq!(activity()?, Some(TurnJobActivity::Cancelling));
        assert!(matches!(
            prepare(3, 5),
            Err(Error::Conflict(
                "unsettled Control fact requires inspection"
            ))
        ));
        let inspected = inspect("cancel-2")?;
        assert_eq!(inspected.state, ActorControlState::Inspected);
        assert_eq!(activity()?, Some(TurnJobActivity::Running));
        // Three records used. Two slots cannot close the next uncertain Control; three can.
        assert!(matches!(
            prepare(3, 5),
            Err(Error::Limit("Actor Control audit capacity exhausted"))
        ));
        assert_eq!(
            store.actor_control_list(&owner, &input.session_id)?,
            [inspected]
        );
        let HostControlStart::Prepared(next) = prepare(3, 6)? else {
            panic!("expected exact-fit intent")
        };
        uncertain(&next)?;
        let closed = inspect("cancel-3")?;
        assert_eq!(closed.state, ActorControlState::Inspected);
        assert_eq!(
            store.actor_control_fact(&owner, &input.session_id, "cancel-3")?,
            closed
        );
        let conn = store.connection()?;
        assert_eq!(events(&conn, &input.session_id)?.len(), 6);
        Ok(())
    }
}
