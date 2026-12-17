//! A scoped read by original direct-send ID, not an operation-key replay.

use super::{
    authorized_origin_in, authorized_target_ref, canonical_target, hash_parts, locator_in,
    operation_request_id, HostOperationKind, Locator,
};
use crate::{db, is_sha256_id, ActorQueueView, SessionStore};
use aw_agent_core::{PrincipalId, Result};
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
        if !is_sha256_id(request_id, "ho_") {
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
    send_snapshot_in(connection, target, &locator).map(Some)
}

fn send_snapshot_in(
    connection: &Connection,
    agent_ref: String,
    locator: &Locator,
) -> Result<SendSnapshot> {
    let custody = locator.queue_custody_in(connection)?;
    // Format only the public Send timestamps, leaving other custody reads raw.
    let mut utc = db(connection.prepare_cached(
        "SELECT strftime('%Y-%m-%dT%H:%M:%S',?1/1000000,'unixepoch') || printf('.%06dZ',?1%1000000),
                strftime('%Y-%m-%dT%H:%M:%S',?2/1000000,'unixepoch') || printf('.%06dZ',?2%1000000)",
    ))?;
    let (created_at, last_updated_at) = db(utc.query_row(
        params![custody.created_at_micros, custody.updated_at_micros],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ))?;
    // Only revision one's server-random custody ref is stable across edits.
    // The derived proof is neither a payload digest nor authority to read.
    let proof = hash_parts(
        b"aw-host-agent-send-task-proof-v1\0",
        &[
            locator.request_id.as_bytes(),
            custody.original.payload_ref.as_bytes(),
        ],
    );
    Ok((
        agent_ref,
        (&custody.current).into(),
        SendReceiptMetadata {
            created_at,
            last_updated_at,
            proof,
        },
    ))
}
