//! Keyed metadata publication; candidate rows and their original audit fact own the result.
use super::{
    canonical_target, nonfinite_locator_in, operation_request_id, record_locator_in,
    HostOperationKind, Locator,
};
use crate::{agent_owner, audit_with_security_metadata, db, harness, AgentPermission};
use aw_agent_core::{Error, PrincipalId, Result};
use aw_control::HarnessPrepareReceipt;
use rusqlite::{params, Connection};

pub(crate) struct HostHarnessOperation {
    caller: PrincipalId,
    scope: harness::Scope,
    request_id: String,
    fingerprint: String,
    derived: bool,
}

impl HostHarnessOperation {
    pub(crate) fn prepare(
        connection: &Connection,
        caller: &PrincipalId,
        origin_ref: &str,
        key: &str,
        fingerprint: String,
        derived: bool,
    ) -> Result<Self> {
        canonical_target(origin_ref, false)?;
        let scope = harness::authorize_origin(connection, caller, origin_ref, false)?;
        let request_id = operation_request_id(&scope.user, &scope.session, &scope.branch, key)?;
        Ok(Self {
            caller: caller.clone(),
            scope,
            request_id,
            fingerprint,
            derived,
        })
    }

    pub(crate) fn replay_in(
        &self,
        connection: &Connection,
    ) -> Result<Option<HarnessPrepareReceipt>> {
        let Some(locator) = nonfinite_locator_in(
            connection,
            &self.caller,
            &self.scope.session,
            &self.request_id,
        )?
        else {
            return Ok(None);
        };
        if locator.kind != HostOperationKind::HarnessPrepare
            || locator.caller_user != self.scope.user
            || locator.origin_branch != self.scope.branch
            || locator.target_session != self.scope.session
            || locator.target_branch != self.scope.branch
            || locator.fingerprint != self.fingerprint
        {
            return Err(Error::Conflict(
                "host operation key was reused with changed semantics",
            ));
        }
        receipt_in(connection, &self.caller, &self.scope.session, &locator).map(Some)
    }

    pub(crate) fn record_in(
        &self,
        connection: &Connection,
        revision: &str,
        expected_digest: &str,
    ) -> Result<HarnessPrepareReceipt> {
        if nonfinite_locator_in(
            connection,
            &self.caller,
            &self.scope.session,
            &self.request_id,
        )?
        .is_some()
        {
            return Err(Error::Conflict(
                "host operation already has original custody",
            ));
        }
        let receipt = harness::receipt_for_candidate_in(
            connection,
            &self.caller,
            &self.scope,
            &self.request_id,
            revision,
        )?;
        if receipt.digest != expected_digest
            || (!self.derived && receipt.digest != self.fingerprint)
        {
            return Err(Error::Storage(
                "harness candidate differs from its operation identity",
            ));
        }
        audit_with_security_metadata(
            connection,
            &self.scope.session,
            &self.caller,
            "harness.prepared",
            serde_json::json!({
                "request_id": self.request_id,
                "fingerprint": self.fingerprint,
                "revision": revision,
                "digest": receipt.digest,
                "derived": self.derived,
            }),
            Some(serde_json::json!({"request_id":self.request_id,"revision":revision})),
        )?;
        record_locator_in(
            connection,
            &self.scope.session,
            &self.caller,
            &Locator {
                version: 1,
                caller_user: self.scope.user.clone(),
                origin_branch: self.scope.branch.clone(),
                request_id: self.request_id.clone(),
                fingerprint: self.fingerprint.clone(),
                kind: HostOperationKind::HarnessPrepare,
                target_session: self.scope.session.clone(),
                target_branch: self.scope.branch.clone(),
                creation: None,
            },
        )?;
        Ok(receipt)
    }
}

pub(super) fn receipt_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_session: &str,
    locator: &Locator,
) -> Result<HarnessPrepareReceipt> {
    if locator.kind != HostOperationKind::HarnessPrepare
        || locator.target_session != origin_session
        || locator.target_branch != locator.origin_branch
    {
        return Err(Error::Storage("invalid harness publication locator"));
    }
    let key = agent_owner::AgentKey::new(origin_session, &locator.origin_branch);
    agent_owner::authorize_permission(connection, caller, key, AgentPermission::View)?;
    let origin_ref = agent_owner::canonical_ref(connection, key)?;
    let scope = harness::authorize_origin(connection, caller, &origin_ref, false)?;
    if scope.user != locator.caller_user {
        return Err(Error::Denied(
            "harness publication belongs to another caller",
        ));
    }
    let mut query = db(connection.prepare(
        "SELECT json_extract(data_json,'$.revision'),json_extract(data_json,'$.fingerprint'),
                json_extract(data_json,'$.digest'),coalesce(json_extract(data_json,'$.derived'),0)
         FROM audit WHERE session_id=?1 AND action='harness.prepared'
           AND json_extract(data_json,'$.request_id')=?2 ORDER BY seq LIMIT 2",
    ))?;
    let values = db(
        query.query_map(params![origin_session, locator.request_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, bool>(3)?,
            ))
        }),
    )?;
    let values = db(values.collect::<rusqlite::Result<Vec<_>>>())?;
    let [(revision, fingerprint, digest, derived)] = values.as_slice() else {
        return Err(Error::Storage(
            "harness publication custody is missing or duplicated",
        ));
    };
    if fingerprint != &locator.fingerprint || (!derived && digest != fingerprint) {
        return Err(Error::Storage(
            "harness publication identity differs from locator",
        ));
    }
    let receipt = harness::receipt_for_candidate_in(
        connection,
        caller,
        &scope,
        &locator.request_id,
        revision,
    )?;
    if &receipt.digest != digest {
        return Err(Error::Storage("harness publication differs from candidate"));
    }
    Ok(receipt)
}
