//! Keyed selection publication in the original host-operation namespace.
use super::{
    nonfinite_locator_in, operation_request_id, record_locator_in, HostOperationKind, Locator,
};
use crate::{agent_owner, audit_with_security_metadata, db, harness};
use aw_agent_core::{Error, HarnessExecutionPin, PrincipalId, Result};
use aw_control::{ActivateHarnessRequest, HarnessActivationReceipt};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};

const ACTION: &str = "harness.activated";

fn fingerprint(request: &ActivateHarnessRequest) -> Result<String> {
    let body = serde_json::to_vec(&("harnesses.activate", request))
        .map_err(|_| Error::Protocol("cannot encode harness activation"))?;
    Ok(format!("{:x}", Sha256::digest(body)))
}

pub(crate) struct HostHarnessActivationOperation {
    caller: PrincipalId,
    origin: harness::Scope,
    target: harness::Scope,
    request: ActivateHarnessRequest,
    locator: Locator,
}

impl HostHarnessActivationOperation {
    pub(crate) fn prepare(
        connection: &Connection,
        caller: &PrincipalId,
        origin_ref: &str,
        key: &str,
        request: &ActivateHarnessRequest,
        creation_key: Option<&aw_control::OperationKey>,
    ) -> Result<Self> {
        request
            .validate()
            .map_err(|error| Error::Config(error.to_string()))?;
        if let Some(key) = creation_key {
            if crate::harness_binding::created_harness_child_in(
                connection, caller, origin_ref, key,
            )? != request.agent_ref
            {
                return Err(Error::Denied(
                    "harness activation targets a different child",
                ));
            }
        }
        let origin = harness::authorize_origin(connection, caller, origin_ref, false)?;
        let target =
            harness::authorize_origin(connection, caller, request.agent_ref.as_str(), false)?;
        let request_id = operation_request_id(&origin.user, &origin.session, &origin.branch, key)?;
        let locator = Locator {
            version: 1,
            caller_user: origin.user.clone(),
            origin_branch: origin.branch.clone(),
            request_id,
            fingerprint: fingerprint(request)?,
            kind: HostOperationKind::HarnessActivate,
            target_session: target.session.clone(),
            target_branch: target.branch.clone(),
            creation: None,
        };
        Ok(Self {
            caller: caller.clone(),
            origin,
            target,
            request: request.clone(),
            locator,
        })
    }

    pub(crate) fn replay_in(
        &self,
        connection: &Connection,
    ) -> Result<Option<HarnessActivationReceipt>> {
        let Some(existing) = nonfinite_locator_in(
            connection,
            &self.caller,
            &self.origin.session,
            &self.locator.request_id,
        )?
        else {
            return Ok(None);
        };
        if existing != self.locator {
            return Err(Error::Conflict(
                "host operation key was reused with changed semantics",
            ));
        }
        receipt_in(connection, &self.caller, &self.origin.session, &existing).map(Some)
    }

    pub(crate) fn record_in(
        &self,
        connection: &Connection,
        next: &HarnessExecutionPin,
    ) -> Result<HarnessActivationReceipt> {
        if nonfinite_locator_in(
            connection,
            &self.caller,
            &self.origin.session,
            &self.locator.request_id,
        )?
        .is_some()
        {
            return Err(Error::Conflict(
                "host operation already has original custody",
            ));
        }
        let receipt = HarnessActivationReceipt {
            request_id: self.locator.request_id.clone(),
            binding: aw_control::HarnessBinding {
                agent_ref: self.request.agent_ref.clone(),
                revision: self.request.revision.clone(),
                digest: next.digest.clone(),
                binding_revision: next.binding_revision.into(),
            },
        };
        receipt
            .validate_for(&self.request)
            .map_err(|_| Error::Storage("invalid activation publication"))?;
        if next.revision != self.request.revision.as_str() {
            return Err(Error::Storage("activation candidate differs from request"));
        }
        audit_with_security_metadata(
            connection,
            &self.target.session,
            &self.caller,
            ACTION,
            serde_json::json!({
                "request_id": self.locator.request_id,
                "fingerprint": self.locator.fingerprint,
                "request": self.request,
                "receipt": receipt,
            }),
            Some(
                serde_json::json!({"request_id":self.locator.request_id,"revision":next.revision}),
            ),
        )?;
        record_locator_in(
            connection,
            &self.origin.session,
            &self.caller,
            &self.locator,
        )?;
        Ok(receipt)
    }
}

pub(super) fn receipt_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_session: &str,
    locator: &Locator,
) -> Result<HarnessActivationReceipt> {
    if locator.kind != HostOperationKind::HarnessActivate {
        return Err(Error::Storage("invalid harness activation locator"));
    }
    let origin_ref = agent_owner::canonical_ref(
        connection,
        agent_owner::AgentKey::new(origin_session, &locator.origin_branch),
    )?;
    let origin = harness::authorize_origin(connection, caller, &origin_ref, false)?;
    if origin.user != locator.caller_user {
        return Err(Error::Denied(
            "harness activation belongs to another caller",
        ));
    }
    let target_ref = agent_owner::canonical_ref(
        connection,
        agent_owner::AgentKey::new(&locator.target_session, &locator.target_branch),
    )?;
    let target = harness::authorize_origin(connection, caller, &target_ref, false)?;
    let mut query = db(connection.prepare(
        "SELECT json_extract(data_json,'$.fingerprint'),json_extract(data_json,'$.request'),
                json_extract(data_json,'$.receipt')
         FROM audit WHERE session_id=?1 AND action=?2
           AND json_extract(data_json,'$.request_id')=?3 ORDER BY seq LIMIT 2",
    ))?;
    let rows = db(
        query.query_map(params![target.session, ACTION, locator.request_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        }),
    )?;
    let rows = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
    let [(stored_fingerprint, request, receipt)] = rows.as_slice() else {
        return Err(Error::Storage(
            "activation publication custody is missing or duplicated",
        ));
    };
    let request: ActivateHarnessRequest = crate::decode(request)?;
    let receipt: HarnessActivationReceipt = crate::decode(receipt)?;
    receipt
        .validate_for(&request)
        .map_err(|_| Error::Storage("invalid activation receipt"))?;
    if stored_fingerprint != &locator.fingerprint
        || fingerprint(&request)? != locator.fingerprint
        || request.agent_ref.as_str() != target_ref
        || receipt.request_id != locator.request_id
    {
        return Err(Error::Storage(
            "activation publication differs from original identity",
        ));
    }
    let digest = harness::candidate_digest_in(
        connection,
        caller,
        &target,
        receipt.binding.revision.as_str(),
    )?;
    if digest != receipt.binding.digest {
        return Err(Error::Storage(
            "activation publication differs from candidate",
        ));
    }
    Ok(receipt)
}
