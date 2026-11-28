//! Host submission identity over the original Actor queue/control custody.
//!
//! One immutable locator is appended in the same transaction as the original
//! Pending queue or Prepared control fact. It has no execution/outcome state.
//! The authenticated caller and bound current Agent anchor replay across targets
//! using the existing audit_by_session index; original owners retain all outcomes.

use crate::{
    actor_control, actor_queue, agent_owner, audit_with_security_metadata, db, user_for_principal,
    ActorControlFact, ActorControlState, ActorQueueView, AgentPermission, SessionStore,
};
use aw_agent_core::{Error, PrincipalId, Result};
use aw_tools::execution_ref::{ExecutionRef, ExecutionSegment};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

const ACTION: &str = "actor.host.operation";
const MAX_ORIGINS_PER_SESSION: u64 = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HostOperationKind {
    Send,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Locator {
    version: u8,
    caller_user: String,
    origin_branch: String,
    request_id: String,
    fingerprint: String,
    kind: HostOperationKind,
    target_session: String,
    target_branch: String,
}

pub(crate) struct HostOperation {
    store: SessionStore,
    caller: PrincipalId,
    origin_session: String,
    agent_ref: String,
    expected_rev: Option<u64>,
    locator: Locator,
}

/// Original queue custody recovered without resolving or waking a live owner.
pub enum AgentSendStart {
    Replay(ActorQueueView),
    Prepared(PreparedAgentSend),
}

/// Opaque, Store-bound authorization preflight; acceptance rechecks authority.
/// Text remains private and is never serialized or included in Debug output.
pub struct PreparedAgentSend {
    pub(crate) operation: HostOperation,
    pub(crate) text: Zeroizing<String>,
}

impl PreparedAgentSend {
    pub fn agent_ref(&self) -> &str {
        &self.operation.agent_ref
    }
    pub fn session_id(&self) -> &str {
        &self.operation.locator.target_session
    }
    pub fn branch_id(&self) -> &str {
        &self.operation.locator.target_branch
    }
    pub fn request_id(&self) -> &str {
        &self.operation.locator.request_id
    }
}

/// Reduced projection of the original control receipt. Applied acknowledges the
/// cancellation control, not terminal execution settlement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentCancelReceipt {
    pub request_id: String,
    pub turn_id: u64,
    pub state: ActorControlState,
}

impl From<&ActorControlFact> for AgentCancelReceipt {
    fn from(fact: &ActorControlFact) -> Self {
        Self {
            request_id: fact.admission.request_id.clone(),
            turn_id: fact.admission.turn_id,
            state: fact.state,
        }
    }
}

// Short-lived handoff; keep preparation inline instead of adding a heap allocation.
#[allow(clippy::large_enum_variant)]
pub enum AgentCancelStart {
    Replay(AgentCancelReceipt),
    Prepared(PreparedAgentCancel),
}

/// Opaque cancellation preflight for one canonical Agent and exact Turn.
pub struct PreparedAgentCancel {
    pub(crate) operation: HostOperation,
    turn_id: u64,
}

impl PreparedAgentCancel {
    pub fn agent_ref(&self) -> &str {
        &self.operation.agent_ref
    }
    pub fn session_id(&self) -> &str {
        &self.operation.locator.target_session
    }
    pub fn branch_id(&self) -> &str {
        &self.operation.locator.target_branch
    }
    pub fn request_id(&self) -> &str {
        &self.operation.locator.request_id
    }
    pub fn turn_id(&self) -> u64 {
        self.turn_id
    }
}

/// Only Prepared permits the original owner to deliver a new Runtime control.
// Short-lived handoff of the existing fact; no extra allocation for dispatch.
#[allow(clippy::large_enum_variant)]
pub enum HostControlStart {
    Prepared(ActorControlFact),
    Replay(AgentCancelReceipt),
}

fn canonical_target(reference: &str, turn: bool) -> Result<(String, Option<u64>)> {
    let parsed = ExecutionRef::parse(reference)
        .map_err(|_| Error::Protocol("invalid canonical Agent execution ref"))?;
    if !parsed.is_canonical() {
        return Err(Error::Protocol("host execution requires a canonical ref"));
    }
    let resolved = parsed
        .resolve(None, None)
        .map_err(|_| Error::Protocol("invalid canonical Agent execution ref"))?;
    let turn_id = match (turn, resolved.suffix()) {
        (false, []) => None,
        (true, [ExecutionSegment::Turn(value)]) => {
            let number = value
                .as_str()
                .parse::<u64>()
                .ok()
                .filter(|number| *number != 0 && number.to_string() == value.as_str())
                .ok_or(Error::Protocol(
                    "Turn handle must be a positive canonical decimal",
                ))?;
            Some(number)
        }
        _ => return Err(Error::Protocol("unexpected host execution ref suffix")),
    };
    Ok((resolved.agent_ref().canonical(), turn_id))
}

fn hash_parts(domain: &[u8], parts: &[&[u8]]) -> String {
    let mut hash = Sha256::new();
    hash.update(domain);
    for part in parts {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    format!("{:x}", hash.finalize())
}

impl HostOperation {
    #[allow(clippy::too_many_arguments)]
    fn prepare(
        store: &SessionStore,
        connection: &Connection,
        caller: &PrincipalId,
        origin_ref: &str,
        agent_ref: String,
        target_ref: &str,
        key: &str,
        text: &str,
        expected_rev: Option<u64>,
        kind: HostOperationKind,
    ) -> Result<Self> {
        if key.is_empty()
            || key.len() > 64
            || !key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-:".contains(&byte))
        {
            return Err(Error::Protocol(
                "host operation key must be 1..64 safe ASCII bytes",
            ));
        }
        canonical_target(origin_ref, false)?;
        let (origin_session, origin_branch) = agent_owner::key_for_ref(connection, origin_ref)?;
        let (target_session, target_branch) = agent_owner::key_for_ref(connection, &agent_ref)?;
        let caller_user = user_for_principal(connection, caller)?
            .ok_or(Error::Denied("host operation caller is unavailable"))?;
        let request_id = format!(
            "ho_{}",
            hash_parts(
                b"aw-host-agent-operation-id-v1\0",
                &[
                    caller_user.as_bytes(),
                    origin_session.as_bytes(),
                    origin_branch.as_bytes(),
                    key.as_bytes()
                ],
            )
        );
        let method = match kind {
            HostOperationKind::Send => "agents.send",
            HostOperationKind::Cancel => "jobs.cancel",
        };
        let revision = expected_rev
            .map(|value| value.to_string())
            .unwrap_or_default();
        let fingerprint = hash_parts(
            b"aw-host-agent-operation-fingerprint-v1\0",
            &[
                method.as_bytes(),
                target_ref.as_bytes(),
                text.as_bytes(),
                revision.as_bytes(),
            ],
        );
        let operation = Self {
            store: store.clone(),
            caller: caller.clone(),
            origin_session,
            agent_ref,
            expected_rev,
            locator: Locator {
                version: 1,
                caller_user,
                origin_branch,
                request_id,
                fingerprint,
                kind,
                target_session,
                target_branch,
            },
        };
        operation.authorize_in(connection, AgentPermission::View)?;
        Ok(operation)
    }

    pub(crate) fn require_store(&self, store: &SessionStore) -> Result<()> {
        if !self.store.shares_owner(store) {
            return Err(Error::Denied(
                "host operation belongs to another live Store owner",
            ));
        }
        Ok(())
    }

    pub(crate) fn expected_rev(&self) -> Option<u64> {
        self.expected_rev
    }

    pub(crate) fn authorize_in(
        &self,
        connection: &Connection,
        permission: AgentPermission,
    ) -> Result<()> {
        if user_for_principal(connection, &self.caller)?.as_deref()
            != Some(self.locator.caller_user.as_str())
        {
            return Err(Error::Denied("host operation caller identity changed"));
        }
        agent_owner::authorize_permission(
            connection,
            &self.caller,
            agent_owner::AgentKey::new(&self.origin_session, &self.locator.origin_branch),
            AgentPermission::View,
        )?;
        let (session, branch) = agent_owner::key_for_ref(connection, &self.agent_ref)?;
        if session != self.locator.target_session || branch != self.locator.target_branch {
            return Err(Error::Conflict("host operation target binding changed"));
        }
        agent_owner::authorize_permission(
            connection,
            &self.caller,
            agent_owner::AgentKey::new(&session, &branch),
            permission,
        )?;
        Ok(())
    }

    pub(crate) fn require_revision_in(&self, connection: &Connection) -> Result<()> {
        if let Some(expected) = self.expected_rev {
            let actual = agent_owner::revision(
                connection,
                agent_owner::AgentKey::new(
                    &self.locator.target_session,
                    &self.locator.target_branch,
                ),
            )?;
            if expected != actual {
                return Err(Error::Conflict("stale Agent revision"));
            }
        }
        Ok(())
    }

    fn exists_in(&self, connection: &Connection) -> Result<bool> {
        // The trusted origin Session is a stable indexed anchor even when the
        // submitted target or method changes. This scans that Session's bounded
        // host origins through audit_by_session; it is not an O(1) key index.
        // Fetch at most two rows so a broken
        // uniqueness invariant is an explicit storage failure, not new intent.
        let mut query = db(connection.prepare(
            "SELECT data_json FROM audit
             WHERE session_id=?1 AND action=?2
               AND json_extract(data_json,'$.request_id')=?3
             ORDER BY seq LIMIT 2",
        ))?;
        let rows = db(query.query_map(
            params![self.origin_session, ACTION, self.locator.request_id],
            |row| row.get::<_, String>(0),
        ))?;
        let values = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
        match values.as_slice() {
            [] => Ok(false),
            [value] => {
                let existing: Locator = crate::decode(value)?;
                if existing != self.locator {
                    return Err(Error::Conflict(
                        "host operation key was reused with changed semantics",
                    ));
                }
                Ok(true)
            }
            _ => Err(Error::Storage("duplicate host operation origin locator")),
        }
    }

    pub(crate) fn queue_replay_in(
        &self,
        connection: &Connection,
    ) -> Result<Option<ActorQueueView>> {
        if !self.exists_in(connection)? {
            return Ok(None);
        }
        let fact = actor_queue::events(connection, &self.locator.target_session)?
            .into_iter()
            .rev()
            .find(|fact| fact.request.request_id == self.locator.request_id)
            .ok_or(Error::Storage(
                "host operation lost its original queue custody",
            ))?;
        if fact.request.session_id != self.locator.target_session
            || fact.request.branch_id != self.locator.target_branch
        {
            return Err(Error::Storage(
                "host queue custody target differs from its origin locator",
            ));
        }
        Ok(Some((&fact).into()))
    }

    pub(crate) fn control_replay_in(
        &self,
        connection: &Connection,
        turn_id: u64,
    ) -> Result<Option<AgentCancelReceipt>> {
        if !self.exists_in(connection)? {
            return Ok(None);
        }
        let fact = actor_control::events(connection, &self.locator.target_session)?
            .into_iter()
            .rev()
            .find(|fact| fact.admission.request_id == self.locator.request_id)
            .ok_or(Error::Storage(
                "host operation lost its original control custody",
            ))?;
        if fact.admission.session_id != self.locator.target_session
            || fact.admission.branch_id != self.locator.target_branch
            || fact.admission.turn_id != turn_id
            || fact.admission.action != crate::ActorControlAction::CancelTurn
        {
            return Err(Error::Storage(
                "host control custody target differs from its origin locator",
            ));
        }
        match fact.state {
            ActorControlState::Applied | ActorControlState::Rejected => Ok(Some((&fact).into())),
            ActorControlState::Prepared
            | ActorControlState::Unknown
            | ActorControlState::Inspected => Err(Error::Conflict(
                "host cancellation outcome is unresolved or inspected; do not replay",
            )),
        }
    }

    fn require_capacity_in(&self, connection: &Connection) -> Result<()> {
        let count: u64 = db(connection.query_row(
            "SELECT COUNT(*) FROM audit WHERE session_id=?1 AND action=?2",
            params![self.origin_session, ACTION],
            |row| row.get(0),
        ))?;
        if count >= MAX_ORIGINS_PER_SESSION {
            return Err(Error::Limit(
                "host operation origin capacity requires inspection",
            ));
        }
        Ok(())
    }

    pub(crate) fn record_in(&self, connection: &Connection) -> Result<()> {
        // This check is inside the original acceptance/preparation transaction;
        // exhaustion cannot publish queue/control custody without its locator.
        self.require_capacity_in(connection)?;
        audit_with_security_metadata(
            connection,
            &self.origin_session,
            &self.caller,
            ACTION,
            serde_json::to_value(&self.locator)
                .map_err(|_| Error::Storage("cannot encode host operation origin"))?,
            Some(
                serde_json::json!({"request_id":self.locator.request_id,"kind":self.locator.kind}),
            ),
        )
    }
}

impl SessionStore {
    #[allow(clippy::too_many_arguments)]
    pub fn agent_send_prepare(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        agent_ref: &str,
        operation_key: &str,
        text: &str,
        expected_rev: Option<u64>,
    ) -> Result<AgentSendStart> {
        if text.is_empty()
            || text.len() > 64 * 1024
            || text
                .chars()
                .any(|value| value.is_control() && value != '\n' && value != '\t')
        {
            return Err(Error::Limit("Agent text must contain 1..65536 safe bytes"));
        }
        let (canonical, _) = canonical_target(agent_ref, false)?;
        let connection = self.connection()?;
        let operation = HostOperation::prepare(
            self,
            &connection,
            caller,
            origin_ref,
            canonical,
            agent_ref,
            operation_key,
            text,
            expected_rev,
            HostOperationKind::Send,
        )?;
        if let Some(receipt) = operation.queue_replay_in(&connection)? {
            return Ok(AgentSendStart::Replay(receipt));
        }
        operation.authorize_in(&connection, AgentPermission::Submit)?;
        operation.require_revision_in(&connection)?;
        operation.require_capacity_in(&connection)?;
        Ok(AgentSendStart::Prepared(PreparedAgentSend {
            operation,
            text: Zeroizing::new(text.to_owned()),
        }))
    }

    pub fn agent_cancel_prepare(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        canonical_turn_ref: &str,
        operation_key: &str,
        expected_rev: Option<u64>,
    ) -> Result<AgentCancelStart> {
        let (agent_ref, turn_id) = canonical_target(canonical_turn_ref, true)?;
        let turn_id = turn_id.ok_or(Error::Protocol("host cancellation requires an exact Turn"))?;
        let connection = self.connection()?;
        let operation = HostOperation::prepare(
            self,
            &connection,
            caller,
            origin_ref,
            agent_ref,
            canonical_turn_ref,
            operation_key,
            "",
            expected_rev,
            HostOperationKind::Cancel,
        )?;
        if let Some(receipt) = operation.control_replay_in(&connection, turn_id)? {
            return Ok(AgentCancelStart::Replay(receipt));
        }
        operation.authorize_in(&connection, AgentPermission::Control)?;
        operation.require_revision_in(&connection)?;
        operation.require_capacity_in(&connection)?;
        Ok(AgentCancelStart::Prepared(PreparedAgentCancel {
            operation,
            turn_id,
        }))
    }

    /// Recover original accepted text custody without requiring a surviving
    /// runtime binding. This does not admit, claim, or wake queued work.
    pub fn agent_send_replay(
        &self,
        prepared: &PreparedAgentSend,
    ) -> Result<Option<ActorQueueView>> {
        prepared.operation.require_store(self)?;
        let connection = self.connection()?;
        prepared
            .operation
            .authorize_in(&connection, AgentPermission::View)?;
        prepared.operation.queue_replay_in(&connection)
    }

    /// Recheck factual replay before touching a live owner, including under its
    /// state lock when another same-key caller may have already settled.
    pub fn agent_cancel_replay(
        &self,
        prepared: &PreparedAgentCancel,
    ) -> Result<Option<AgentCancelReceipt>> {
        prepared.operation.require_store(self)?;
        let connection = self.connection()?;
        prepared
            .operation
            .authorize_in(&connection, AgentPermission::View)?;
        prepared
            .operation
            .control_replay_in(&connection, prepared.turn_id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ActorControlAction, ActorControlAdmission, ActorQueueRequest, AgentPermissions, QueueTarget,
    };
    use aw_store_api::{SessionBackend, SessionBinding};
    use std::{
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    struct PrivateTemp(PathBuf);
    impl Drop for PrivateTemp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn host_operations_recheck_authority_and_share_one_cross_target_identity() {
        let temp = PrivateTemp(std::env::temp_dir().join(format!(
            "aw-host-operation-{}-{}", std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
        )));
        aw_platform::ensure_private_dir(&temp.0).unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let owner = PrincipalId::new("internal:fixture:host-operation-owner").unwrap();
        let caller = PrincipalId::new("internal:fixture:host-operation-caller").unwrap();
        let binding = SessionBinding {
            working_directory: temp.0.clone(),
            tool_root: temp.0.clone(),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "fixture".into(),
            destination_fingerprint: "0".repeat(64),
        };
        let create = |title| {
            let (session, branch) = store.create(&owner, title, binding.clone()).unwrap();
            let bound = store
                .agent_binding(&owner, &session.id, &branch.id)
                .unwrap();
            let reference = format!(
                "/d:{}/i:{}/p:{}/a:{}",
                bound.domain_handle,
                bound.identity_handle,
                bound.project_handle,
                bound.agent_handle
            );
            (session, branch, bound, reference)
        };
        let (origin, _, origin_binding, origin_ref) = create("origin");
        let (target, _, _, target_ref) = create("target");
        let group = store
            .create_principal_group(
                &owner,
                Some(&origin_binding.domain_handle),
                "Host submitters",
                &[caller.clone()],
            )
            .unwrap();
        let grant = |reference: &str, permissions| {
            let revision = store.agent_get(&owner, reference).unwrap().rev;
            store
                .agent_access_set_ref(
                    &owner,
                    reference,
                    &group.reference,
                    Some(permissions),
                    revision,
                )
                .unwrap()
        };
        grant(&origin_ref, AgentPermissions::VIEW_ONLY);
        let permissions = AgentPermissions {
            view: true,
            submit: true,
            control: true,
            ..Default::default()
        };
        grant(&target_ref, permissions);
        let epoch = store
            .workspace_writer(&owner, None, &target.workspace_id)
            .unwrap()
            .writer_epoch;
        let queue_request = |prepared: &PreparedAgentSend| ActorQueueRequest {
            request_id: prepared.request_id().to_owned(),
            session_id: prepared.session_id().to_owned(),
            branch_id: prepared.branch_id().to_owned(),
            recipient_site: "local".into(),
            sender: "r9g1a1g1".into(),
            message_id: 0,
            writer_epoch: epoch,
            target: QueueTarget::Auto,
            priority: 0,
        };
        let AgentSendStart::Prepared(send) = store
            .agent_send_prepare(
                &caller,
                &origin_ref,
                &target_ref,
                "revoked-send",
                "not accepted",
                None,
            )
            .unwrap()
        else {
            panic!("new send unexpectedly replayed")
        };
        let turn_ref = format!("{target_ref}/t:1");
        let AgentCancelStart::Prepared(cancel) = store
            .agent_cancel_prepare(&caller, &origin_ref, &turn_ref, "revoked-cancel", None)
            .unwrap()
        else {
            panic!("new cancel unexpectedly replayed")
        };

        // Preparation carries no surviving permission. Both original mutation
        // transactions must reject the revoked caller before publishing custody.
        grant(&target_ref, AgentPermissions::VIEW_ONLY);
        assert!(matches!(
            store.agent_send_accept(&owner, &send, queue_request(&send)),
            Err(Error::Denied(_))
        ));
        let control = ActorControlAdmission {
            request_id: cancel.request_id().to_owned(),
            input_request_id: "fixture-input".into(),
            session_id: cancel.session_id().to_owned(),
            branch_id: cancel.branch_id().to_owned(),
            writer_epoch: epoch,
            turn_id: cancel.turn_id(),
            sender: "r9g1a1g1".into(),
            target: "r9g1a1g1".into(),
            message_id: 2,
            action: ActorControlAction::CancelTurn,
        };
        assert!(matches!(
            store.actor_control_prepare_host(&owner, &cancel, control),
            Err(Error::Denied(_))
        ));
        assert!(store
            .actor_queue_list(&owner, &target.id)
            .unwrap()
            .is_empty());
        assert!(store
            .actor_control_list(&owner, &target.id)
            .unwrap()
            .is_empty());
        let locator_count = || {
            store
                .connection()
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM audit WHERE session_id=?1 AND action=?2",
                    params![origin.id, ACTION],
                    |row| row.get::<_, u64>(0),
                )
                .unwrap()
        };
        assert_eq!(locator_count(), 0);

        let revision = grant(&target_ref, permissions).rev;
        let prepare = || match store
            .agent_send_prepare(
                &caller,
                &origin_ref,
                &target_ref,
                "one-intent",
                "accepted once",
                Some(revision),
            )
            .unwrap()
        {
            AgentSendStart::Prepared(request) => request,
            AgentSendStart::Replay(_) => panic!("pre-acceptance request unexpectedly replayed"),
        };
        let first = prepare();
        let concurrent = prepare();
        let accepted = store
            .agent_send_accept(&owner, &first, queue_request(&first))
            .unwrap();
        let repeated = store
            .agent_send_accept(&owner, &concurrent, queue_request(&concurrent))
            .unwrap();
        assert_eq!(accepted, repeated);
        assert_eq!(locator_count(), 1);
        assert_eq!(store.actor_queue_list(&owner, &target.id).unwrap().len(), 1);

        // Origin lookup spans destination Sessions and both methods. Semantic
        // changes cannot escape the original receipt by deriving another ID.
        assert!(matches!(
            store.agent_send_prepare(
                &caller,
                &origin_ref,
                &origin_ref,
                "one-intent",
                "accepted once",
                Some(revision),
            ),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.agent_cancel_prepare(
                &caller,
                &origin_ref,
                &turn_ref,
                "one-intent",
                Some(revision),
            ),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.agent_send_prepare(
                &caller,
                &origin_ref,
                &target_ref,
                "one-intent",
                "changed text",
                Some(revision),
            ),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.agent_send_prepare(
                &caller,
                &origin_ref,
                &target_ref,
                "one-intent",
                "accepted once",
                None,
            ),
            Err(Error::Conflict(_))
        ));
        let AgentSendStart::Replay(replay) = store
            .agent_send_prepare(
                &caller,
                &origin_ref,
                &target_ref,
                "one-intent",
                "accepted once",
                Some(revision),
            )
            .unwrap()
        else {
            panic!("accepted intent lost its original receipt")
        };
        assert_eq!(replay, accepted);
        assert_eq!(locator_count(), 1);
    }
}
