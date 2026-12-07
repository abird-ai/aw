//! A scoped read by original direct-send ID, not an operation-key replay.

use super::{
    authorized_origin_in, authorized_target_ref, canonical_target, hash_parts, locator_in,
    operation_request_id, HostOperationKind, Locator,
};
use crate::{actor_queue, db, ActorQueueFact, ActorQueueView, QueueState, SessionStore};
use aw_agent_core::{Error, PrincipalId, Result};
use rusqlite::{params, Connection};

/// Factual UTC audit times and a stable, unguessable projection of the first Queue entry.
/// The proof identifies retained custody; it never authorizes access to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendReceiptMetadata {
    pub created_at: String,
    pub last_updated_at: String,
    pub proof: String,
}

type SendSnapshot = (String, ActorQueueView, SendReceiptMetadata);

pub(super) fn digest_id(value: &str, prefix: &str) -> bool {
    value.strip_prefix(prefix).is_some_and(|digest| {
        digest.len() == 64
            && digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

impl SessionStore {
    /// Return the target, current Queue receipt and metadata in one authorized snapshot.
    /// At publication, require the ID to match the caller's original submission key.
    pub fn host_send_receipt_by_id(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        request_id: &str,
        expected_key: Option<&aw_control::OperationKey>,
    ) -> Result<Option<SendSnapshot>> {
        if !digest_id(request_id, "ho_") {
            return Ok(None);
        }
        canonical_target(origin_ref, false)?;
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let (session, branch, user) = authorized_origin_in(&transaction, caller, origin_ref)?;
        if let Some(key) = expected_key {
            if operation_request_id(&user, &session, &branch, key.as_str())? != request_id {
                return Ok(None);
            }
        }
        let receipt =
            send_at_origin_in(&transaction, caller, &session, &branch, &user, request_id)?;
        db(transaction.commit())?;
        Ok(receipt)
    }
}

pub(super) fn send_at_origin_in(
    connection: &Connection,
    caller: &PrincipalId,
    session: &str,
    branch: &str,
    user: &str,
    request_id: &str,
) -> Result<Option<SendSnapshot>> {
    let Some(locator) = locator_in(connection, session, request_id)?.filter(|locator| {
        locator.caller_user == user
            && locator.origin_branch == branch
            && locator.kind == HostOperationKind::Send
    }) else {
        return Ok(None);
    };
    let target = authorized_target_ref(connection, caller, &locator)?;
    queue_span_in(connection, target, &locator).map(Some)
}

fn queue_span_in(
    connection: &Connection,
    agent_ref: String,
    locator: &Locator,
) -> Result<SendSnapshot> {
    let (first, latest, created_at, last_updated_at) = queue_endpoints_in(connection, locator)?;
    // Only revision one's server-random custody ref is stable across edits.
    // The derived proof is neither a payload digest nor authority to read.
    let proof = hash_parts(
        b"aw-host-agent-send-task-proof-v1\0",
        &[locator.request_id.as_bytes(), first.payload_ref.as_bytes()],
    );
    Ok((
        agent_ref,
        (&latest).into(),
        SendReceiptMetadata {
            created_at,
            last_updated_at,
            proof,
        },
    ))
}

pub(super) fn queue_endpoints_in(
    connection: &Connection,
    locator: &Locator,
) -> Result<(ActorQueueFact, ActorQueueFact, String, String)> {
    queue_span_by_id_in(
        connection,
        &locator.target_session,
        &locator.target_branch,
        &locator.request_id,
    )
}

pub(super) fn queue_span_by_id_in(
    connection: &Connection,
    session: &str,
    branch: &str,
    request_id: &str,
) -> Result<(ActorQueueFact, ActorQueueFact, String, String)> {
    // Select endpoints by sequence, not wall time, within the original bounded
    // Session Queue. Decode at most two facts; never open an encrypted item.
    let (first, latest, created_at, updated_at): (String, String, String, String) = db(connection.query_row(
            "WITH span AS (
                 SELECT MIN(seq) AS lo, MAX(seq) AS hi FROM audit
                 WHERE session_id=?1 AND action=?2 AND json_extract(data_json,'$.request.request_id')=?3
             )
             SELECT f.data_json, l.data_json,
                    strftime('%Y-%m-%dT%H:%M:%S',f.created_at/1000000,'unixepoch') || printf('.%06dZ',f.created_at%1000000),
                    strftime('%Y-%m-%dT%H:%M:%S',l.created_at/1000000,'unixepoch') || printf('.%06dZ',l.created_at%1000000)
             FROM span JOIN audit f ON f.seq=span.lo JOIN audit l ON l.seq=span.hi",
            params![session, actor_queue::ACTION, request_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ))?;
    let first: ActorQueueFact = crate::decode(&first)?;
    let latest: ActorQueueFact = crate::decode(&latest)?;
    let matches = |fact: &ActorQueueFact| {
        fact.request.session_id == session
            && fact.request.branch_id == branch
            && fact.request.request_id == request_id
    };
    if !matches(&first)
        || !matches(&latest)
        || first.revision != 1
        || first.state != QueueState::Pending
        || first.claim.is_some()
        || !digest_id(&first.payload_ref, "sec_")
    {
        return Err(Error::Storage("invalid original Queue custody"));
    }
    Ok((first, latest, created_at, updated_at))
}
