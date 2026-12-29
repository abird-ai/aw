//! Add, edit and delete share one writer transaction. Send has a
//! separate runtime handoff and settlement boundary.
use super::*;
use actor_queue::PreparedQueueCustody;
use serde_json::json;

enum Caller<'a> {
    Direct,
    Keyed(&'a str),
    Control(&'a str),
}

#[derive(Clone, Copy)]
enum Draft<'a> {
    Add(&'a [AgentInputAdd], Option<u64>),
    Edit(&'a str, &'a AgentInputEdit, u64),
    Delete(&'a [String], u64),
}

fn validate_position(before: Option<&str>, after: Option<&str>) -> Result<()> {
    if before.is_some() && after.is_some() {
        return Err(Error::Denied(
            "staged input position accepts only one of before or after",
        ));
    }
    if let Some(id) = before.or(after) {
        validate_request_id(id)?;
    }
    Ok(())
}

impl Draft<'_> {
    fn validate(self) -> Result<(AgentInputMutationOperation, Option<u64>)> {
        use AgentInputMutationOperation as Op;
        match self {
            Self::Add(items, rev) => {
                if items.is_empty() || items.len() > MAX_ITEMS {
                    return Err(Error::Limit("invalid staged Agent input add count"));
                }
                for item in items {
                    validate_text(&item.text)?;
                    validate_position(item.before.as_deref(), item.after.as_deref())?;
                }
                Ok((Op::Add, rev))
            }
            Self::Edit(id, edit, rev) => {
                validate_request_id(id)?;
                if edit.text.is_none()
                    && edit.intent.is_none()
                    && edit.before.is_none()
                    && edit.after.is_none()
                {
                    return Err(Error::Denied("staged input edit has no changes"));
                }
                if let Some(text) = &edit.text {
                    validate_text(text)?;
                }
                let (before, after) = (edit.before.as_deref(), edit.after.as_deref());
                validate_position(before, after)?;
                if before.or(after) == Some(id) {
                    return Err(Error::Denied("staged input cannot move relative to itself"));
                }
                Ok((Op::Edit, Some(rev)))
            }
            Self::Delete(ids, rev) => {
                if ids.is_empty() || ids.len() > MAX_ITEMS {
                    return Err(Error::Limit("invalid staged Agent input delete count"));
                }
                let mut seen = BTreeSet::new();
                for id in ids {
                    validate_request_id(id)?;
                    if !seen.insert(id) {
                        return Err(Error::Denied("duplicate staged Agent input id"));
                    }
                }
                Ok((Op::Delete, Some(rev)))
            }
        }
    }

    // Keep the original v1 request fingerprints, including sorted delete IDs.
    fn semantic(self) -> serde_json::Value {
        match self {
            Self::Add(items, rev) => json!({"items":items, "rev":rev}),
            Self::Edit(id, edit, rev) => json!({"id":id, "edit":edit, "rev":rev}),
            Self::Delete(ids, rev) => {
                let mut sorted: Vec<_> = ids.iter().collect();
                sorted.sort_unstable();
                json!({"ids": sorted, "rev":rev})
            }
        }
    }
}

impl SessionStore {
    pub fn host_inputs_add<'a>(
        &self,
        actor: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        canonical_ref: &'a str,
        operation_key: &str,
        additions: &[AgentInputAdd],
        expected_rev: u64,
    ) -> Result<AgentInputMutationReceipt> {
        self.host_inputs_add_with_status(
            actor,
            origin,
            canonical_ref,
            operation_key,
            additions,
            expected_rev,
        )
        .map(|(receipt, _)| receipt)
    }

    /// Returns the original receipt and `true` only if this call staged the drafts.
    pub fn host_inputs_add_with_status<'a>(
        &self,
        actor: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        canonical_ref: &'a str,
        operation_key: &str,
        additions: &[AgentInputAdd],
        expected_rev: u64,
    ) -> Result<(AgentInputMutationReceipt, bool)> {
        self.mutate_draft_with_status::<ReceiptProjection>(
            actor,
            AgentInputTarget::bound(origin, canonical_ref),
            Draft::Add(additions, Some(expected_rev)),
            Caller::Control(operation_key),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn host_inputs_edit<'a>(
        &self,
        actor: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        canonical_ref: &'a str,
        operation_key: &str,
        id: &str,
        edit: AgentInputEdit,
        expected_rev: u64,
    ) -> Result<AgentInputMutationReceipt> {
        self.mutate_draft::<ReceiptProjection>(
            actor,
            AgentInputTarget::bound(origin, canonical_ref),
            Draft::Edit(id, &edit, expected_rev),
            Caller::Control(operation_key),
        )
    }

    pub fn host_inputs_delete<'a>(
        &self,
        actor: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        canonical_ref: &'a str,
        operation_key: &str,
        ids: &[String],
        expected_rev: u64,
    ) -> Result<AgentInputMutationReceipt> {
        self.mutate_draft::<ReceiptProjection>(
            actor,
            AgentInputTarget::bound(origin, canonical_ref),
            Draft::Delete(ids, expected_rev),
            Caller::Control(operation_key),
        )
    }

    pub fn agent_inputs_add(
        &self,
        actor: &PrincipalId,
        canonical_ref: &str,
        additions: &[AgentInputAdd],
        expected_rev: Option<u64>,
    ) -> Result<AgentInputPlanSnapshot> {
        self.mutate_draft::<PlanProjection>(
            actor,
            canonical_ref.into(),
            Draft::Add(additions, expected_rev),
            Caller::Direct,
        )
    }

    pub fn agent_inputs_add_host<'a>(
        &self,
        actor: &PrincipalId,
        target: impl Into<AgentInputTarget<'a>>,
        request_id: &str,
        additions: &[AgentInputAdd],
        expected_rev: Option<u64>,
    ) -> Result<AgentInputPlanSnapshot> {
        self.mutate_draft::<PlanProjection>(
            actor,
            target.into(),
            Draft::Add(additions, expected_rev),
            Caller::Keyed(request_id),
        )
    }

    pub fn agent_inputs_edit(
        &self,
        actor: &PrincipalId,
        canonical_ref: &str,
        id: &str,
        edit: AgentInputEdit,
        expected_rev: u64,
    ) -> Result<AgentInputPlanSnapshot> {
        self.mutate_draft::<PlanProjection>(
            actor,
            canonical_ref.into(),
            Draft::Edit(id, &edit, expected_rev),
            Caller::Direct,
        )
    }

    pub fn agent_inputs_edit_host<'a>(
        &self,
        actor: &PrincipalId,
        target: impl Into<AgentInputTarget<'a>>,
        request_id: &str,
        id: &str,
        edit: AgentInputEdit,
        expected_rev: u64,
    ) -> Result<AgentInputPlanSnapshot> {
        self.mutate_draft::<PlanProjection>(
            actor,
            target.into(),
            Draft::Edit(id, &edit, expected_rev),
            Caller::Keyed(request_id),
        )
    }

    pub fn agent_inputs_delete(
        &self,
        actor: &PrincipalId,
        canonical_ref: &str,
        ids: &[String],
        expected_rev: u64,
    ) -> Result<AgentInputPlanSnapshot> {
        self.mutate_draft::<PlanProjection>(
            actor,
            canonical_ref.into(),
            Draft::Delete(ids, expected_rev),
            Caller::Direct,
        )
    }

    pub fn agent_inputs_delete_host<'a>(
        &self,
        actor: &PrincipalId,
        target: impl Into<AgentInputTarget<'a>>,
        request_id: &str,
        ids: &[String],
        expected_rev: u64,
    ) -> Result<AgentInputPlanSnapshot> {
        self.mutate_draft::<PlanProjection>(
            actor,
            target.into(),
            Draft::Delete(ids, expected_rev),
            Caller::Keyed(request_id),
        )
    }

    fn mutate_draft<P: MutationProjection>(
        &self,
        actor: &PrincipalId,
        target: AgentInputTarget<'_>,
        change: Draft<'_>,
        caller: Caller<'_>,
    ) -> Result<P::Output> {
        self.mutate_draft_with_status::<P>(actor, target, change, caller)
            .map(|(output, _)| output)
    }

    fn mutate_draft_with_status<P: MutationProjection>(
        &self,
        actor: &PrincipalId,
        target: AgentInputTarget<'_>,
        change: Draft<'_>,
        caller: Caller<'_>,
    ) -> Result<(P::Output, bool)> {
        let (operation, expected_rev) = change.validate()?;
        let control;
        let fingerprint;
        let (host, identity) = match caller {
            Caller::Direct => (None, None),
            Caller::Keyed(id) => {
                validate_request_id(id)?;
                fingerprint = mutation_fingerprint(operation.as_str(), target, change.semantic())?;
                (None, Some((id, fingerprint.as_str())))
            }
            Caller::Control(operation_key) => {
                control = self.prepare_host_input_operation(
                    actor,
                    target
                        .origin_ref()
                        .ok_or(Error::Protocol("missing Input operation origin"))?,
                    target.reference,
                    operation_key,
                    operation,
                    change.semantic(),
                )?;
                (
                    Some(&control),
                    Some((control.request_id(), control.fingerprint())),
                )
            }
        };
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if let Some(host) = host {
            host.check_in(self, actor, &tx)?;
        }
        let (session, branch, permissions) = target.view_in(&tx, actor)?;
        let user = crate::user_for_principal(&tx, actor)?
            .ok_or(Error::Denied("Agent input caller unavailable"))?;
        if let Some((id, fingerprint)) = identity {
            if let Some(state) = replay_state_in(
                &tx,
                &user,
                id,
                operation.as_str(),
                fingerprint,
                &session,
                &branch,
            )? {
                if state != AgentInputMutationState::Applied {
                    return Err(Error::Conflict(
                        "staged Agent input request is non-retryable; inspect its mutation receipt",
                    ));
                }
                let captured = P::capture(&tx, self, actor, host)?;
                drop(tx);
                drop(connection);
                return Ok((P::finish(self, actor, target, captured)?, false));
            }
        }
        require_open(&tx, &session, &branch)?;
        target.writers_in(&tx, &session)?;
        let current = plan_rev(&tx, &session, &branch)?;
        require_rev(current, expected_rev)?;
        let agent = agent_owner::AgentKey::new(&session, &branch);
        let writes = self.apply_draft_in(&tx, agent, permissions, &user, change)?;
        let next = advance_plan(&tx, actor, agent, current)?;
        if let Some((id, fingerprint)) = identity {
            let result = match change {
                Draft::Add(..) => json!({"ids":writes.added,"inputs_rev":next}),
                Draft::Edit(id, ..) => json!({"id":id,"inputs_rev":next}),
                Draft::Delete(ids, _) => json!({"ids":ids,"inputs_rev":next}),
            };
            if let Some(host) = host {
                host.record_in(self, actor, &tx)?;
            }
            insert_receipt_in(
                &tx,
                &MutationReceipt {
                    actor_user: user,
                    request_id: id.to_owned(),
                    operation: operation.as_str().into(),
                    fingerprint: fingerprint.to_owned(),
                    session,
                    branch,
                    state: AgentInputMutationState::Applied,
                    resulting_inputs_rev: Some(next),
                    result_json: result.to_string(),
                },
                None,
            )?;
        }
        let captured = P::capture(&tx, self, actor, host)?;
        writes.persist()?;
        // An ambiguous commit must not erase possibly published payloads.
        db(tx.commit())?;
        drop(connection);
        self.signal_event_wake();
        if !writes.retired.is_empty() {
            if let Some(vault) = writes
                .vault
                .or_else(|| self.existing_local_secret_store().ok())
            {
                for old in &writes.retired {
                    let _ = old.discard(&vault);
                }
            }
        }
        Ok((P::finish(self, actor, target, captured)?, true))
    }

    fn apply_draft_in<'a>(
        &self,
        tx: &Connection,
        agent: agent_owner::AgentKey<'_>,
        permissions: AgentPermissions,
        actor_user: &str,
        change: Draft<'a>,
    ) -> Result<DraftWrites<'a>> {
        let (session, branch) = (agent.session, agent.branch);
        let items = load_items(tx, session, branch)?;
        let mut writes = DraftWrites::default();
        match change {
            Draft::Add(additions, rev) => {
                if items.len() + additions.len() > MAX_ITEMS {
                    return Err(Error::Limit("staged Agent input plan capacity reached"));
                }
                let turns = PlanTurns::read(tx, session, branch)?;
                for addition in additions {
                    permissions
                        .require(addition.intent.permission(AgentInputMutationOperation::Add))?;
                    turns.validate(&addition.intent)?;
                    if let Some(anchor) = addition.before.as_ref().or(addition.after.as_ref()) {
                        if rev.is_none() {
                            return Err(Error::Conflict(
                                "relative staged input insertion requires inputs_rev",
                            ));
                        }
                        if !items.iter().any(|i| &i.id == anchor) {
                            return Err(Error::Denied(
                                "staged input position anchor does not exist",
                            ));
                        }
                    }
                }
                // Open once before inserting the first draft: a pre-existing
                // draft without a key is recovery, never first use.
                writes.vault = Some(self.local_secret_store_in(tx)?);
                writes.added.reserve(additions.len());
                writes.pending.reserve(additions.len());
                let when = now();
                for addition in additions {
                    let id = mint_id()?;
                    let prepared =
                        actor_queue::mint_prepared_queue_custody("staged", &id, &addition.text)?;
                    let order = insertion_order(
                        tx,
                        session,
                        branch,
                        addition.before.as_deref(),
                        addition.after.as_deref(),
                    )?;
                    let (kind, turn) = addition.intent.stored();
                    db(tx.execute(
                        "INSERT INTO agent_input_plan_items(
                         session_id,branch_id,input_id,intent_kind,target_turn,order_key,
                         creator_handle,source_kind,last_editor_handle,payload_ref,payload_sha256,
                         created_at,updated_at
                     ) VALUES(?1,?2,?3,?4,?5,?6,?7,'host',?7,?8,?9,?10,?10)",
                        params![
                            session,
                            branch,
                            id,
                            kind,
                            turn,
                            order,
                            actor_user,
                            prepared.payload_ref,
                            prepared.payload_sha256,
                            when
                        ],
                    ))?;
                    writes.added.push(id);
                    writes.pending.push((prepared, &addition.text));
                }
            }
            Draft::Edit(id, edit, _) => {
                let old = items
                    .into_iter()
                    .find(|item| item.id == id)
                    .ok_or(Error::Denied("staged input item does not exist"))?;
                old.require_permission(permissions, actor_user, AgentInputMutationOperation::Edit)?;
                let next_intent = edit.intent.as_ref().unwrap_or(&old.intent);
                permissions.require(next_intent.permission(AgentInputMutationOperation::Edit))?;
                PlanTurns::read(tx, session, branch)?.validate(next_intent)?;
                let order = if edit.before.is_some() || edit.after.is_some() {
                    insertion_order(
                        tx,
                        session,
                        branch,
                        edit.before.as_deref(),
                        edit.after.as_deref(),
                    )?
                } else {
                    old.order
                };
                let (kind, turn) = next_intent.stored();
                let replacement = edit
                    .text
                    .as_deref()
                    .map(|text| {
                        actor_queue::mint_prepared_queue_custody("staged", id, text)
                            .map(|custody| (custody, text))
                    })
                    .transpose()?;
                let (payload_ref, payload_sha256) = match &replacement {
                    Some((new, _)) => (&new.payload_ref, &new.payload_sha256),
                    None => (&old.payload_ref, &old.payload_sha256),
                };
                db(tx.execute(
                    "UPDATE agent_input_plan_items
                 SET intent_kind=?1,target_turn=?2,order_key=?3,last_editor_handle=?4,
                     payload_ref=?5,payload_sha256=?6,updated_at=MAX(?7,updated_at+1)
                 WHERE session_id=?8 AND branch_id=?9 AND input_id=?10",
                    params![
                        kind,
                        turn,
                        order,
                        actor_user,
                        payload_ref,
                        payload_sha256,
                        now(),
                        session,
                        branch,
                        id
                    ],
                ))?;
                if let Some(replacement) = replacement {
                    writes.vault = Some(self.existing_local_secret_store()?);
                    writes.retired.push(PreparedQueueCustody {
                        payload_ref: old.payload_ref,
                        payload_sha256: old.payload_sha256,
                    });
                    writes.pending.push(replacement);
                }
            }
            Draft::Delete(ids, _) => {
                let mut by_id = items
                    .into_iter()
                    .map(|item| (item.id.clone(), item))
                    .collect::<BTreeMap<_, _>>();
                for id in ids {
                    let item = by_id
                        .remove(id)
                        .ok_or(Error::Denied("staged input item does not exist"))?;
                    item.require_permission(
                        permissions,
                        actor_user,
                        AgentInputMutationOperation::Delete,
                    )?;
                    writes.retired.push(PreparedQueueCustody {
                        payload_ref: item.payload_ref,
                        payload_sha256: item.payload_sha256,
                    });
                    db(tx.execute(
                        "DELETE FROM agent_input_plan_items
                     WHERE session_id=?1 AND branch_id=?2 AND input_id=?3",
                        params![session, branch, id],
                    ))?;
                }
            }
        }
        Ok(writes)
    }
}

#[derive(Default)]
struct DraftWrites<'a> {
    added: Vec<String>,
    pending: Vec<(PreparedQueueCustody, &'a str)>,
    retired: Vec<PreparedQueueCustody>,
    vault: Option<crate::LocalSecretStore>,
}

impl DraftWrites<'_> {
    fn persist(&self) -> Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let vault = self
            .vault
            .as_ref()
            .ok_or(Error::Storage("staged payload lacks a vault"))?;
        for (index, (prepared, text)) in self.pending.iter().enumerate() {
            if let Err(error) = prepared.write(vault, text) {
                // No SQL commit attempted; only the completed prefix is ours.
                for (written, _) in &self.pending[..index] {
                    let _ = written.discard(vault);
                }
                return Err(error);
            }
        }
        Ok(())
    }
}
