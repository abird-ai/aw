//! A finite mutation has one keyed claim. Prove its exact original publication
//! and keep the current writer, Store ACL and disclosure fenced across handoff.
use super::*;
use aw_control::{FiniteRef, TurnRef};
use rusqlite::Transaction;

pub(super) fn target<'a>(locator: &'a Locator, caller: &PrincipalId) -> Result<&'a FiniteRef> {
    let origin = match &locator.kind {
        HostOperationKind::FiniteCancel(origin) if !origin.target.is_node() => origin.as_ref(),
        HostOperationKind::FiniteSend(send) => &send.owner,
        _ => return Err(Error::Storage("invalid finite operation target")),
    };
    if &origin.actor != caller {
        return Err(Error::Denied(
            "finite operation requires its original caller",
        ));
    }
    Ok(&origin.target)
}

pub(super) fn authorize_receipt(
    c: &Connection,
    caller: &PrincipalId,
    origin_session: &str,
    locator: &Locator,
) -> Result<[u8; 32]> {
    if locator.target_session != origin_session || locator.target_branch != locator.origin_branch {
        return Err(Error::Storage(
            "finite operation escaped its original Agent",
        ));
    }
    let owner = agent_owner::AgentKey::new(&locator.target_session, &locator.target_branch);
    turn_disclosure(c, caller, owner, target(locator, caller)?)
}

fn turn_disclosure(
    c: &Connection,
    caller: &PrincipalId,
    owner: agent_owner::AgentKey<'_>,
    reference: &FiniteRef,
) -> Result<[u8; 32]> {
    let turn = TurnRef::new(reference.parent_turn_ref())
        .map_err(|_| Error::Storage("invalid stored finite Job parent"))?;
    if turn.agent_ref() != agent_owner::canonical_ref(c, owner)? {
        return Err(Error::Storage("finite Job parent differs from its locator"));
    }
    let (local, generation) =
        crate::history_owner::turn_children_origin(c, caller, owner, turn.turn_id(), &|| Ok(()))?;
    if !local {
        return Err(Error::Denied("finite operation requires its original Turn"));
    }
    Ok(generation)
}

/// The exact caller, target and Store authority before waiting for the writer queue.
pub struct FiniteSendAuthority {
    caller: PrincipalId,
    reference: FiniteRef,
    scope: StoreScope,
    control: [u8; 32],
    disclosure: [u8; 32],
}

impl SessionStore {
    pub fn finite_send_authority(
        &self,
        caller: &PrincipalId,
        origin: &str,
        reference: &FiniteRef,
    ) -> Result<FiniteSendAuthority> {
        if reference.agent_ref() != origin {
            return Err(Error::Denied("Process input requires its original Agent"));
        }
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let (session, branch) = agent_owner::key_for_ref(&tx, origin)?;
        let owner = agent_owner::AgentKey::new(&session, &branch);
        let control =
            agent_owner::authorize_permission(&tx, caller, owner, AgentPermission::Control)?
                .access_generation;
        Ok(FiniteSendAuthority {
            caller: caller.clone(),
            reference: reference.clone(),
            scope: StoreScope::load(&tx)?,
            control,
            disclosure: turn_disclosure(&tx, caller, owner, reference)?,
        })
    }
}

pub(super) fn outcome_in<T: serde::de::DeserializeOwned>(
    c: &Connection,
    locator: &Locator,
    action: &str,
) -> Result<Option<T>> {
    let mut query = db(c.prepare_cached(
        "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2
            AND json_extract(data_json,'$.request_id')=?3 ORDER BY seq LIMIT 2",
    ))?;
    let mut rows = db(query.query(params![locator.target_session, action, locator.request_id]))?;
    let Some(row) = db(rows.next())? else {
        return Ok(None);
    };
    let value = crate::decode(&db(row.get::<_, String>(0))?)?;
    if db(rows.next())?.is_some() {
        return Err(Error::Storage("duplicate finite operation outcome"));
    }
    Ok(Some(value))
}

pub(super) fn record_outcome(
    c: &Connection,
    op: &HostOperation,
    action: &str,
    outcome: serde_json::Value,
) -> Result<()> {
    audit_with_security_metadata(
        c,
        &op.locator.target_session,
        &op.caller,
        action,
        outcome,
        Some(serde_json::json!({"request_id": op.locator.request_id})),
    )
}

pub(super) struct FiniteFence {
    writer_epoch: u64,
    generation: String,
    scope: StoreScope,
    control_generation: [u8; 32],
    input_disclosure: Option<[u8; 32]>,
}

pub(super) enum Handoff<T> {
    Accepted(T),
    Refused(Option<Error>), // withhold even the refusal if current View was lost
}

impl FiniteFence {
    pub(super) fn claim_in(
        tx: &Transaction<'_>,
        op: &HostOperation,
        epoch: u64,
        generation: &str,
        before_wait: Option<FiniteSendAuthority>,
    ) -> Result<Self> {
        let disclosure = authorize_receipt(tx, &op.caller, &op.origin_session, &op.locator)?;
        crate::workspace_writer::verify_writer_epoch_for_session(
            tx,
            &op.locator.target_session,
            epoch,
        )?;
        let control_generation = Self::control_generation(tx, op, epoch, generation)?;
        let scope = StoreScope::load(tx)?;
        if let Some(prior) = &before_wait {
            if prior.caller != op.caller
                || &prior.reference != target(&op.locator, &op.caller)?
                || prior.scope != scope
                || prior.control != control_generation
                || prior.disclosure != disclosure
            {
                return Err(Error::Denied("original finite operation authority changed"));
            }
        }
        op.record_in(tx)?;
        Ok(Self {
            writer_epoch: epoch,
            generation: generation.to_owned(),
            scope,
            control_generation,
            input_disclosure: before_wait.map(|prior| prior.disclosure),
        })
    }

    fn control_generation(
        tx: &Transaction<'_>,
        op: &HostOperation,
        epoch: u64,
        generation: &str,
    ) -> Result<[u8; 32]> {
        let locator = &op.locator;
        let owner = agent_owner::AgentKey::new(&locator.target_session, &locator.target_branch);
        let access =
            agent_owner::authorize_permission(tx, &op.caller, owner, AgentPermission::Control)?;
        let binding = crate::agent_binding_unchecked(tx, owner.session, owner.branch)?;
        let root = target(locator, &op.caller)?.root_ref();
        let (publication, _) = crate::job_exposure::original_publication(
            tx,
            op.caller.as_str(),
            &binding,
            generation,
            root,
        )?;
        if publication.writer_epoch != epoch {
            return Err(Error::Conflict("original finite Job writer changed"));
        }
        Ok(access.access_generation)
    }

    /// A retired writer cannot append a new outcome. The prior locator survives.
    pub(super) fn check_custody(&self, tx: &Transaction<'_>, op: &HostOperation) -> Result<()> {
        if self.scope != StoreScope::load(tx)? || !op.exists_in(tx)? {
            return Err(Error::Conflict(
                "original finite operation claim is unavailable",
            ));
        }
        crate::workspace_writer::verify_writer_epoch_for_session(
            tx,
            &op.locator.target_session,
            self.writer_epoch,
        )?;
        if user_for_principal(tx, &op.caller)?.as_deref() != Some(&op.locator.caller_user) {
            return Err(Error::Denied("original finite operation caller changed"));
        }
        Ok(())
    }

    /// Enter only the synchronous original-owner effect under this IMMEDIATE
    /// transaction. Post-dispatch uncertainty must be returned as Transport.
    pub(super) fn handoff<T>(
        &self,
        tx: &Transaction<'_>,
        op: &HostOperation,
        apply: impl FnOnce() -> Result<T>,
    ) -> Result<Handoff<T>> {
        self.check_custody(tx, op)?;
        match authorize_receipt(tx, &op.caller, &op.origin_session, &op.locator) {
            Ok(current) if self.input_disclosure.is_some_and(|prior| prior != current) => {
                return Ok(Handoff::Refused(None))
            }
            Ok(_) => (),
            Err(error @ (Error::Denied(_) | Error::Conflict(_))) => {
                return Ok(Handoff::Refused(Some(error)))
            }
            Err(error) => return Err(error),
        }
        let result = Self::control_generation(tx, op, self.writer_epoch, &self.generation)
            .and_then(|generation| {
                if generation != self.control_generation {
                    return Err(Error::Denied("original finite operation authority changed"));
                }
                apply()
            });
        match result {
            Ok(value) => Ok(Handoff::Accepted(value)),
            Err(
                Error::Denied(_) | Error::Conflict(_) | Error::BeforeDispatch(_) | Error::Cancelled,
            ) => Ok(Handoff::Refused(None)),
            Err(error) => Err(error),
        }
    }
}
