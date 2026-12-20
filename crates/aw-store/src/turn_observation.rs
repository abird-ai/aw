//! Exact, read-only Turn observations over the original run and result owners.
//!
//! A settled run and attachment to an Agent's current history are independent.
//! This projection never retries, attaches, recovers or wakes an execution.

use crate::{agent_owner, context, db, host_operation, AgentPermission, SessionStore};
use aw_agent_core::{Error, PrincipalId, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Maximum UTF-8 bytes of public answer returned by one Turn observation.
pub const MAX_TURN_ANSWER_BYTES: usize = 64 * 1024;

/// Turn allocation is Session-wide; execution custody is branch-local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgentBranchActivity {
    pub next_turn: u64,
    /// An unresolved active-run pointer still excludes idle history reads.
    pub has_active_run: bool,
    pub active_turn: Option<u64>,
}

pub(super) fn running_turn_in(
    c: &Connection,
    session: &str,
    branch: &str,
    run: Option<&str>,
) -> Result<Option<u64>> {
    Ok(running_turn_with_epoch_in(c, session, branch, run)?.map(|(turn, _)| turn))
}

pub(super) fn running_turn_with_epoch_in(
    c: &Connection,
    session: &str,
    branch: &str,
    run: Option<&str>,
) -> Result<Option<(u64, u64)>> {
    let Some(run) = run else {
        return Ok(None);
    };
    db(c.query_row(
        "SELECT turn_id,produced_from_writer_epoch FROM runs
         WHERE id=?1 AND session_id=?2 AND branch_id=?3 AND status='running'",
        params![run, session, branch],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional())
}

/// Fresh model effects must still belong to the original running Turn and writer.
pub(crate) fn running_actor_in(
    c: &Connection,
    agent: agent_owner::AgentKey<'_>,
    turn: u64,
) -> Result<PrincipalId> {
    let active: Option<(String, u64)> = db(c
        .query_row(
            "SELECT r.identity_json,r.produced_from_writer_epoch
         FROM runs r JOIN branches b ON b.active_run=r.id
         WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3
           AND r.status='running' AND b.session_id=?1 AND b.id=?2",
            params![agent.session, agent.branch, turn],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional())?;
    let (identity, epoch) = active.ok_or(Error::Denied(
        "model effect requires the currently running original Turn",
    ))?;
    let identity: aw_agent_core::InvocationIdentity = crate::decode(&identity)?;
    crate::workspace_writer::verify_writer_epoch_for_session(c, agent.session, epoch)?;
    Ok(identity.actor)
}

/// Original durable run status, independent of attachment or provider uncertainty.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
    Incomplete,
    Interrupted,
}

impl TurnStatus {
    pub(crate) fn parse(value: &str) -> Result<Self> {
        match value {
            "running" => Ok(Self::Running),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            "incomplete" => Ok(Self::Incomplete),
            "interrupted" => Ok(Self::Interrupted),
            _ => Err(Error::Storage("invalid original Turn status")),
        }
    }
}

/// Original result attachment fact. A conflict does not discard the paid result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnAttachment {
    Pending,
    Attached,
    Conflict,
    /// Legacy run retained without an attached final result.
    Unattached,
}

impl TurnAttachment {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "pending" => Ok(Self::Pending),
            "attached" => Ok(Self::Attached),
            "conflict" => Ok(Self::Conflict),
            "unattached" => Ok(Self::Unattached),
            _ => Err(Error::Storage("invalid original Turn attachment")),
        }
    }
}

/// Bounded public presentation of an immutable final Turn, with no prompt,
/// provider error, invocation identity, private context or tool receipt payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AgentTurnResult {
    pub answer: String,
    pub answer_truncated: bool,
    /// The original final Turn's retained fact, not a live reconciliation action.
    pub needs_reconciliation: bool,
}

/// One exact original Turn; retries allocate distinct Turns rather than replacing it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AgentTurnView {
    pub execution_ref: String,
    pub status: TurnStatus,
    pub attachment: TurnAttachment,
    /// True only when the original attempt's dispatch state is explicitly unknown.
    pub provider_dispatch_unknown: bool,
    /// Present whenever the original run retains a final result, even when its
    /// attachment is pending or conflicted.
    pub result: Option<AgentTurnResult>,
}

fn result_in(
    connection: &Connection,
    session: &str,
    node: &str,
    turn_id: u64,
) -> Result<AgentTurnResult> {
    // Extract only the public fields. BLOB slicing bounds allocation by bytes
    // without loading/deserializing the private Turn payload into this API.
    // SQLite may return NULL when slicing an empty BLOB. Normalize that slice;
    // the independent JSON type and byte length still reject absent/non-text answers.
    let (id, answer_type, bytes, answer_bytes, needs_reconciliation): (
        u64,
        String,
        Vec<u8>,
        usize,
        bool,
    ) = db(connection.query_row(
        "SELECT json_extract(payload,'$.id'),json_type(payload,'$.answer'),
                COALESCE(substr(CAST(json_extract(payload,'$.answer') AS BLOB),1,?3),X''),
                length(CAST(json_extract(payload,'$.answer') AS BLOB)),
                COALESCE(json_extract(payload,'$.needs_reconciliation'),0)
         FROM nodes WHERE session_id=?1 AND id=?2 AND kind='turn'",
        params![session, node, MAX_TURN_ANSWER_BYTES],
        |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        },
    ))?;
    if id != turn_id || answer_type != "text" {
        return Err(Error::Storage(
            "final result differs from its original Turn",
        ));
    }
    let answer = match String::from_utf8(bytes) {
        Ok(answer) => answer,
        Err(error) if error.utf8_error().error_len().is_none() => {
            // A byte limit may split the final UTF-8 character. Remove only that
            // incomplete suffix; malformed stored UTF-8 remains an error.
            let boundary = error.utf8_error().valid_up_to();
            let mut bytes = error.into_bytes();
            bytes.truncate(boundary);
            String::from_utf8(bytes)
                .map_err(|_| Error::Storage("invalid UTF-8 in final Turn answer"))?
        }
        Err(_) => return Err(Error::Storage("invalid UTF-8 in final Turn answer")),
    };
    Ok(AgentTurnResult {
        answer_truncated: answer_bytes > answer.len(),
        answer,
        needs_reconciliation,
    })
}

/// Original origin and target View gates, shared by get and conditional reads.
pub(crate) struct ReadAuthority {
    pub origin_session: String,
    pub origin: crate::AgentAccessEvidence,
    pub session: String,
    pub branch: String,
    pub target: crate::AgentAccessEvidence,
}

pub(crate) fn authorize_read_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    agent_ref: &str,
) -> Result<ReadAuthority> {
    host_operation::canonical_target(origin_ref, false)?;
    let view = |reference| agent_owner::view_for_ref(connection, caller, reference);
    let (origin_session, origin_branch, origin) = view(origin_ref)?;
    let (session, branch, target) = if origin_ref == agent_ref {
        (origin_session.clone(), origin_branch, origin)
    } else {
        view(agent_ref)?
    };
    Ok(ReadAuthority {
        origin_session,
        origin,
        session,
        branch,
        target,
    })
}

/// Point status for an exact local execution. Node IDs stay private; a final
/// pointer is evidence of retention, not permission to release an answer.
pub(crate) struct TurnMetadata {
    pub status: TurnStatus,
    pub attachment: TurnAttachment,
    pub provider_dispatch_unknown: bool,
    pub(crate) disclosure_node: String,
    pub(crate) has_result: bool,
}

/// Does not select the final Turn payload. Requires both exact Agent Views
/// for this caller in this read transaction and independently checks node
/// disclosure. Not an admission position or proof of inherited membership.
pub(crate) fn metadata_in(
    connection: &Connection,
    caller: &PrincipalId,
    authority: &ReadAuthority,
    turn_id: u64,
) -> Result<Option<TurnMetadata>> {
    metadata_for_view_in(
        connection,
        caller,
        agent_owner::AgentKey::new(&authority.session, &authority.branch),
        turn_id,
    )
}

/// Requires the caller's target View in this same read snapshot.
pub(crate) fn metadata_for_view_in(
    connection: &Connection,
    caller: &PrincipalId,
    agent_owner::AgentKey { session, branch }: agent_owner::AgentKey<'_>,
    turn_id: u64,
) -> Result<Option<TurnMetadata>> {
    // SQLite owns positive signed integer IDs.
    let Ok(stored_turn_id) = i64::try_from(turn_id) else {
        return Ok(None);
    };
    let row: Option<(String, String, String, Option<String>, String)> = db(connection
        .query_row(
            "SELECT r.status,r.attach_status,r.prompt_node,r.final_node,a.dispatch_state
             FROM runs r LEFT JOIN llm_attempts a ON a.run_id=r.id
             WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3",
            params![session, branch, stored_turn_id],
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
    let Some((status, attachment, prompt_node, final_node, dispatch_state)) = row else {
        return Ok(None);
    };
    let has_result = final_node.is_some();
    let disclosure_node = final_node.unwrap_or(prompt_node);
    // Retain imported/derived source gates even after a checkpoint.
    context::authorize_node(connection, session, &disclosure_node, caller)?;
    let provider_dispatch_unknown = match dispatch_state.as_str() {
        "unknown" => true,
        "admitted" | "provider_started" | "provider_settled" => false,
        _ => return Err(Error::Storage("invalid original Turn dispatch state")),
    };
    Ok(Some(TurnMetadata {
        status: TurnStatus::parse(&status)?,
        attachment: TurnAttachment::parse(&attachment)?,
        provider_dispatch_unknown,
        disclosure_node,
        has_result,
    }))
}

/// Original Turn projection and the node whose disclosure was checked.
pub(crate) fn turn_in(
    connection: &Connection,
    caller: &PrincipalId,
    authority: &ReadAuthority,
    canonical_turn_ref: &str,
    turn_id: u64,
    content: crate::SnapshotContent,
) -> Result<(Option<AgentTurnView>, Option<String>)> {
    let Some(metadata) = metadata_in(connection, caller, authority, turn_id)? else {
        return Ok((None, None));
    };
    let observation = AgentTurnView {
        execution_ref: canonical_turn_ref.to_owned(),
        status: metadata.status,
        attachment: metadata.attachment,
        provider_dispatch_unknown: metadata.provider_dispatch_unknown,
        result: if metadata.has_result && content == crate::SnapshotContent::Full {
            Some(result_in(
                connection,
                &authority.session,
                &metadata.disclosure_node,
                turn_id,
            )?)
        } else {
            None
        },
    };
    Ok((Some(observation), Some(metadata.disclosure_node)))
}

/// Branch-local run ownership and the Session allocator. Callers prove tree
/// access and Agent View in this transaction before projecting either value.
pub(crate) fn branch_activity_in(
    c: &Connection,
    session: &str,
    branch: &str,
) -> Result<AgentBranchActivity> {
    let (next_turn, run): (u64, Option<String>) = db(c
        .query_row(
            "SELECT s.next_turn,b.active_run FROM branches b JOIN sessions s ON s.id=b.session_id
                 WHERE b.id=?1 AND b.session_id=?2",
            params![branch, session],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional())?
    .ok_or(Error::Denied("Agent branch is unavailable"))?;
    let active_turn = running_turn_in(c, session, branch, run.as_deref())?;
    Ok(AgentBranchActivity {
        next_turn,
        has_active_run: run.is_some(),
        active_turn,
    })
}

pub(crate) fn exact_turn_target(reference: &str) -> Result<(String, u64)> {
    let (agent, turn) = host_operation::canonical_target(reference, true)?;
    Ok((
        agent,
        turn.ok_or(Error::Protocol("Turn reference is required"))?,
    ))
}

impl SessionStore {
    /// Read one exact branch's activity under both the Session tree and Agent View gates.
    pub fn agent_branch_activity(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<AgentBranchActivity> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        context::authorize_tree(&tx, session, actor)?;
        db(tx
            .query_row(
                "SELECT 1 FROM branches WHERE session_id=?1 AND id=?2",
                params![session, branch],
                |_| Ok(()),
            )
            .optional())?
        .ok_or(Error::Denied("Agent branch is unavailable"))?;
        agent_owner::authorize_permission(
            &tx,
            actor,
            agent_owner::AgentKey::new(session, branch),
            AgentPermission::View,
        )?;
        let activity = branch_activity_in(&tx, session, branch)?;
        db(tx.commit())?;
        Ok(activity)
    }

    /// Observe an exact canonical Turn using fresh origin, target and original
    /// context disclosure authority in one read transaction.
    ///
    /// None means this owner retains no run for that exact Agent and Turn.
    /// Inherited history, queue settlement and active-run absence do not supply
    /// an execution outcome. Reads never acquire execution custody.
    pub fn agent_turn_get(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        canonical_turn_ref: &str,
    ) -> Result<Option<AgentTurnView>> {
        let (agent_ref, turn_id) = exact_turn_target(canonical_turn_ref)?;
        self.read_agent_snapshot(|tx| {
            let authority = authorize_read_in(tx, caller, origin_ref, &agent_ref)?;
            turn_in(
                tx,
                caller,
                &authority,
                canonical_turn_ref,
                turn_id,
                crate::SnapshotContent::Full,
            )
            .map(|(observation, _)| observation)
        })
    }

    /// Recheck disclosure of the exact, previously read Turn without loading
    /// its answer or replacing the original projection.
    pub fn require_host_turn_view(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        canonical_turn_ref: &str,
    ) -> Result<()> {
        let (agent_ref, turn) = exact_turn_target(canonical_turn_ref)?;
        self.require_host_agent_view(caller, origin_ref, &agent_ref, Some(turn))
    }
}
