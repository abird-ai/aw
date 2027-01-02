//! Creation identity over original publication and external construction custody.

use super::{
    canonical_target, nonfinite_locator_in, operation_request_id, record_locator_in,
    HostOperationKind, Locator,
};
use crate::{
    agent_host, agent_owner, construction_receipt, db, user_for_principal, AgentPermission,
    AgentSnapshot,
};
use aw_agent_core::{Error, PrincipalId, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

/// Original construction state. Applied means durable publication, not activation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentCreateState {
    Prepared,
    Applied,
    Rejected,
    Unknown,
}

/// Public creation custody; private candidate IDs and payload locations stay private.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentCreateReceipt {
    pub request_id: String,
    pub state: AgentCreateState,
    pub agent_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_input: Option<aw_control::InputSubmission>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum CreateCustody {
    Task,
    Publication,
}

/// One in-process intent; outcomes remain with the original construction owner.
pub(crate) struct HostCreateOperation {
    caller: PrincipalId,
    caller_user: String,
    origin_session: String,
    origin_branch: String,
    request_id: String,
    fingerprint: String,
    custody: CreateCustody,
}

impl HostCreateOperation {
    pub(crate) fn prepare(
        connection: &Connection,
        caller: &PrincipalId,
        origin_ref: &str,
        key: &str,
        fingerprint: String,
        has_task: bool,
    ) -> Result<Self> {
        canonical_target(origin_ref, false)?;
        let (origin_session, origin_branch) = agent_owner::key_for_ref(connection, origin_ref)?;
        let caller_user = user_for_principal(connection, caller)?
            .ok_or(Error::Denied("host operation caller is unavailable"))?;
        let request_id = operation_request_id(&caller_user, &origin_session, &origin_branch, key)?;
        let operation = Self {
            caller: caller.clone(),
            caller_user,
            origin_session,
            origin_branch,
            request_id,
            fingerprint,
            custody: if has_task {
                CreateCustody::Task
            } else {
                CreateCustody::Publication
            },
        };
        operation.authorize_in(connection)?;
        Ok(operation)
    }

    pub(crate) fn request_id(&self) -> &str {
        &self.request_id
    }

    pub(crate) fn authorize_in(&self, connection: &Connection) -> Result<()> {
        if user_for_principal(connection, &self.caller)?.as_deref()
            != Some(self.caller_user.as_str())
        {
            return Err(Error::Denied("host operation caller identity changed"));
        }
        agent_owner::authorize_permission(
            connection,
            &self.caller,
            agent_owner::AgentKey::new(&self.origin_session, &self.origin_branch),
            AgentPermission::View,
        )?;
        Ok(())
    }

    /// Exact replay precedes fresh construction and live activation lookup.
    pub(crate) fn replay_in(&self, connection: &Connection) -> Result<Option<AgentSnapshot>> {
        self.authorize_in(connection)?;
        let Some(locator) = nonfinite_locator_in(
            connection,
            &self.caller,
            &self.origin_session,
            &self.request_id,
        )?
        else {
            return Ok(None);
        };
        if locator.kind != HostOperationKind::Create
            || locator.caller_user != self.caller_user
            || locator.origin_branch != self.origin_branch
            || locator.fingerprint != self.fingerprint
            || locator.creation != Some(self.custody)
        {
            return Err(Error::Conflict(
                "host operation key was reused with changed semantics",
            ));
        }
        let (receipt, _) =
            publication_in(connection, &self.caller, &self.origin_session, &locator)?;
        match receipt.state {
            AgentCreateState::Applied => {
                let reference = receipt.agent_ref.ok_or(Error::Storage(
                    "applied Agent creation lost its published reference",
                ))?;
                agent_host::snapshot_in(connection, &self.caller, &reference).map(Some)
            }
            AgentCreateState::Prepared | AgentCreateState::Rejected | AgentCreateState::Unknown => {
                Err(Error::Conflict(
                    "Agent create request is non-retryable; inspect its original receipt",
                ))
            }
        }
    }

    /// Called only inside original preparation/publication's write transaction.
    pub(crate) fn record_in(
        &self,
        connection: &Connection,
        target_session: &str,
        target_branch: &str,
    ) -> Result<()> {
        self.authorize_in(connection)?;
        if nonfinite_locator_in(
            connection,
            &self.caller,
            &self.origin_session,
            &self.request_id,
        )?
        .is_some()
        {
            return Err(Error::Conflict(
                "host operation already has original custody; inspect before retrying",
            ));
        }
        record_locator_in(
            connection,
            &self.origin_session,
            &self.caller,
            &Locator {
                version: 1,
                caller_user: self.caller_user.clone(),
                origin_branch: self.origin_branch.clone(),
                request_id: self.request_id.clone(),
                fingerprint: self.fingerprint.clone(),
                kind: HostOperationKind::Create,
                target_session: target_session.to_owned(),
                target_branch: target_branch.to_owned(),
                creation: Some(self.custody),
            },
        )
    }

    pub(crate) fn publication_identity(&self) -> serde_json::Value {
        serde_json::json!({
            "request_id": self.request_id,
            "fingerprint": self.fingerprint,
        })
    }
}

pub(super) fn receipt_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_session: &str,
    locator: &Locator,
) -> Result<AgentCreateReceipt> {
    let (mut receipt, task) = publication_in(connection, caller, origin_session, locator)?;
    if let Some(task) = task {
        let crate::actor_queue::QueueCustody {
            original: first,
            current: latest,
            ..
        } = crate::actor_queue::custody_in(
            connection,
            &locator.target_session,
            &locator.target_branch,
            &task.queue_request_id,
        )?;
        if first.request.sender != "host:create"
            || latest.request.sender != first.request.sender
            || first.payload_ref != task.payload_ref
            || first.payload_sha256 != task.payload_sha256
        {
            return Err(Error::Storage(
                "initial Input differs from its construction custody",
            ));
        }
        // A pending edit keeps the Queue ID, but replaces the original write-once payload.
        if latest.payload_ref == task.payload_ref && latest.payload_sha256 == task.payload_sha256 {
            receipt.initial_input = Some(crate::ActorQueueView::from(&latest).into());
        }
    }
    Ok(receipt)
}

// Keyed replay needs only the publication. The optional task is returned only
// under the same Manage grant as agent_created_initial_task.
fn publication_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_session: &str,
    locator: &Locator,
) -> Result<(
    AgentCreateReceipt,
    Option<construction_receipt::InitialTask>,
)> {
    let (state, agent_ref, mut task) = match locator.creation {
        Some(CreateCustody::Task) => {
            let operation = construction_receipt::ConstructionOperation::AgentCreate;
            let scope = operation.scope(
                &locator.caller_user,
                agent_owner::AgentKey::new(origin_session, &locator.origin_branch),
            );
            let receipt = construction_receipt::lookup_in(
                connection,
                operation,
                &scope,
                &locator.request_id,
            )?
            .ok_or(Error::Storage(
                "host creation lost its original task preparation",
            ))?;
            receipt.require_actor(connection, caller)?;
            let candidate = receipt.candidate.agent_ids()?;
            if receipt.fingerprint != locator.fingerprint
                || receipt.creator != locator.caller_user
                || receipt.parent_session_id != origin_session
                || receipt.parent_branch_id != locator.origin_branch
                || candidate.session != locator.target_session
                || candidate.branch != locator.target_branch
            {
                return Err(Error::Storage(
                    "host creation task custody differs from its origin locator",
                ));
            }
            let state = match receipt.state {
                construction_receipt::PreparationState::Prepared => AgentCreateState::Prepared,
                construction_receipt::PreparationState::Applied => AgentCreateState::Applied,
                construction_receipt::PreparationState::Rejected => AgentCreateState::Rejected,
                construction_receipt::PreparationState::Unknown => AgentCreateState::Unknown,
            };
            (state, receipt.result_ref, receipt.task)
        }
        Some(CreateCustody::Publication) => {
            // Metadata-only creation has no external preparation. Its original
            // immutable publication fact and locator commit in the same transaction.
            let (reference, _) = published_child_in(connection, locator)?.ok_or(Error::Storage(
                "host creation lost its original publication",
            ))?;
            (AgentCreateState::Applied, Some(reference), None)
        }
        None => return Err(Error::Storage("host creation has no original custody kind")),
    };
    if (state == AgentCreateState::Applied) != agent_ref.is_some() {
        return Err(Error::Storage(
            "invalid original Agent creation result state",
        ));
    }
    if let Some(reference) = &agent_ref {
        let target = agent_owner::AgentKey::new(&locator.target_session, &locator.target_branch);
        let access =
            agent_owner::authorize_permission(connection, caller, target, AgentPermission::View)?;
        if !access.effective_permissions.manage {
            task = None;
        }
        if agent_owner::canonical_ref(connection, target)? != *reference {
            return Err(Error::Storage(
                "host creation published reference differs from its original candidate",
            ));
        }
    } else {
        task = None;
    }
    Ok((
        AgentCreateReceipt {
            request_id: locator.request_id.clone(),
            state,
            agent_ref,
            initial_input: None,
        },
        task,
    ))
}

/// The same immutable agent.created fact commits for both kinds of keyed creation.
/// Retain its access and history origin when selecting a private child by key.
pub(super) fn published_child_in(
    connection: &Connection,
    locator: &Locator,
) -> Result<Option<(String, bool)>> {
    let mut query = db(connection.prepare_cached(
        "SELECT json_extract(data_json,'$.branch_id'), json_extract(data_json,'$.ref'),
                json_extract(data_json,'$.host_operation.fingerprint'),
                (json_extract(data_json,'$.access.mode') IS 'private'
                 AND json_type(data_json,'$.from') IS 'null')
         FROM audit WHERE session_id=?1 AND action='agent.created'
           AND json_extract(data_json,'$.host_operation.request_id')=?2
         ORDER BY seq LIMIT 2",
    ))?;
    let mut rows = db(query.query(params![locator.target_session, locator.request_id]))?;
    let Some(row) = db(rows.next())? else {
        return Ok(None);
    };
    let branch: String = db(row.get(0))?;
    let reference: String = db(row.get(1))?;
    let fingerprint: String = db(row.get(2))?;
    let private = db(row.get(3))?;
    if branch != locator.target_branch
        || fingerprint != locator.fingerprint
        || db(rows.next())?.is_some()
    {
        return Err(Error::Storage("invalid original Agent publication"));
    }
    Ok(Some((reference, private)))
}
