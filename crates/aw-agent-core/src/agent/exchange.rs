//! Recovery of an open direct Turn. No Actor/worker claim can be inferred
//! from a journal scope. Those owners must retain their original gates.
use super::*;
use journal::exchange::*;

impl Agent {
    pub(super) fn check_exchange(&self, selected: &ProviderSelection) -> Result<()> {
        let journal = self.journal.as_deref().ok_or(INVALID)?;
        if self.request_journal.is_some()
            || self.executor.is_some()
            || self.execution_binding.is_some()
            || self.execution_scope.is_some()
            || self.frozen_harness.is_some()
            || self.revision_policy.is_some()
            || !self.compaction.empty()
            || !self.turn_hooks().is_empty()
            || self.turn_context_program().is_some()
            || !self.context_blocks().is_empty()
            || self.needs_reconciliation()
            || self.options.retry.pre_dispatch_retries != 0
            || journal.retry_tool_turn().is_some()
            || journal.wants_retry_projection()
            || selected.provider().delegated_binding().is_some()
            || journal.invocation_scope()?.is_none()
            || journal.owner_incarnation().is_none()
        {
            return Err(Error::Unavailable(
                "exchange requires a plain scoped direct owner",
            ));
        }
        let identity = selected.identity();
        let current =
            self.default_pool
                .select(&identity.actor, &identity.account_id, &identity.model)?;
        if !selected.same_selection(&current) {
            return Err(INVALID);
        }
        selected.revalidate()
    }

    /// Claim the current journal's sealed Read successor, not a new Turn.
    /// Failed or abandoned claims require explicit owner reconciliation.
    pub async fn continue_exchange<F>(
        &mut self,
        expected: &ExchangeRef,
        operation: &str,
        selected: &ProviderSelection,
        cancel: CancellationToken,
        on_event: F,
    ) -> Result<Turn>
    where
        F: FnMut(&AgentEvent) -> Result<()> + Send,
    {
        self.check_exchange(selected)?;
        if expected.head == [0; 32]
            || expected.turn != self.next_turn_id()
            || self.journal_scope()?.as_ref() != Some(&expected.scope)
            || operation.is_empty()
            || operation.len() > 256
            || operation.chars().any(char::is_control)
        {
            return Err(INVALID);
        }
        let owner = self
            .journal
            .as_deref()
            .and_then(|j| j.exchanges())
            .ok_or(INVALID)?;
        if owner.head(expected.turn)? != expected.head {
            return Err(INVALID);
        }
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let claim = tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(Error::Cancelled),
            result = owner.claim(expected, operation) => result,
        };
        let claim = claim.inspect_err(|error| {
            // An interrupted handoff may already have fenced the old writer.
            self.persistence_fault |= matches!(
                error,
                Error::Cancelled | Error::Timeout | Error::Storage(_) | Error::StorageDetail(_)
            );
        })?;
        if claim.binding.reference() != expected
            || claim.binding.operation() != operation
            || self.journal_owner_incarnation() != Some(claim.binding.incarnation())
            || claim
                .prefix
                .invocations
                .iter()
                .any(|i| &i.identity != selected.identity())
        {
            self.persistence_fault = true;
            return Err(INVALID);
        }
        let input = (
            claim.prefix.prompt.clone(),
            claim.source.clone(),
            Some(Box::new(claim)),
        );
        let result = Box::pin(self.generate_inner(
            selected,
            input,
            cancel.cancelled(),
            (on_event, true),
            None,
            &TurnOptions::default(),
        ))
        .await;
        // A claimed Turn can also fail before the driver reaches admission.
        self.persistence_fault |= result.is_err();
        result.map(Generation::into_turn)
    }
}

// Rebuild only the portable counters and used IDs. Finished Read waves have
// the same ReadyModel state as their ordered singleton receipt sequence.
pub(super) fn fold(machine: &mut TurnMachine, prefix: &Turn) -> Result<()> {
    for group in OrderedMessages::new(&prefix.context_messages)?
        .groups()
        .skip(1)
    {
        let calls = group[0]
            .tool_calls
            .iter()
            .map(|c| ProposedCall {
                id: &c.id,
                name: &c.name,
            })
            .collect::<Vec<_>>();
        portable_step(machine.begin_model())?;
        portable_step(machine.propose_batch(&calls, true))?;
        portable_step(machine.admit_batch())?;
        for call in calls {
            portable_step(machine.prepare_tool(call.id, PortableEffect::Read))?;
            portable_step(machine.intent_recorded())?;
            portable_step(machine.start_effect(true))?;
            portable_step(machine.settle_effect())?;
            portable_step(machine.receipt_recorded())?;
        }
    }
    Ok(())
}

pub(crate) struct Cursor<'a> {
    pub(super) owner: &'a dyn ExchangeJournal,
    scope: InvocationScope,
    deadline: Instant,
    grants: Vec<tool::CapturedToolGrant>,
    claimed: Option<ExchangeBinding>,
    pub(super) pending: bool,
}
impl<'a> Cursor<'a> {
    pub(super) fn new(
        owner: &'a dyn ExchangeJournal,
        scope: InvocationScope,
        deadline: Instant,
        grants: Vec<tool::CapturedToolGrant>,
        claim: Option<&ClaimedExchange>,
    ) -> Result<Self> {
        for g in &grants {
            let b = g.binding();
            if b.effect != ToolEffect::Read
                || b.source != ToolSource::trusted_host()
                || b.claim_route.is_some()
            {
                return Err(INVALID);
            }
        }
        Ok(Self {
            owner,
            scope,
            deadline,
            grants,
            claimed: claim.map(|c| c.binding.clone()),
            pending: claim.is_some(),
        })
    }

    pub(crate) fn validate_dispatch(
        &self,
        agent: &Agent,
        context: &InvocationContext,
        binding: Option<&ExchangeBinding>,
    ) -> Result<()> {
        self.check(agent, &context.identity.actor)?;
        if context.scope.as_ref() != Some(&self.scope) {
            return Err(INVALID);
        }
        if let Some(binding) = binding {
            if binding.reference().next_ordinal != context.ordinal
                || binding.reference().turn != context.turn_id
                || agent.journal_owner_incarnation() != Some(binding.incarnation())
            {
                return Err(INVALID);
            }
            self.owner.revalidate(binding)?;
        } else if context.ordinal != 1 {
            return Err(INVALID);
        }
        // A ready future can win a timeout after slow admission or transport setup.
        if Instant::now() >= self.deadline {
            return Err(Error::Timeout);
        }
        Ok(())
    }

    fn check(&self, agent: &Agent, actor: &PrincipalId) -> Result<()> {
        if agent.journal_scope()?.as_ref() != Some(&self.scope) {
            return Err(INVALID);
        }
        for grant in &self.grants {
            if agent.requires_native_approval(&grant.binding().name)
                || agent.tools.pinned_tool(&grant.binding().name).is_none()
            {
                return Err(Error::Denied(
                    "exchange requires versioned Reads without approval",
                ));
            }
            grant.require_registration(&agent.tools)?;
            grant.with_revalidated_binding(&agent.binding_authority, actor, || Ok(()))?;
            if !agent
                .tools
                .allows_bound(actor, &agent.tool_policy, &grant.binding().name, None)
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
}

impl<F> services::Services<'_, F> {
    /// Freeze the offer after policy narrowing, before begin_model. Only the
    /// existing owner seals. Recovery compares the already consumed claim.
    pub(super) async fn successor(&mut self) -> Result<Option<Box<ExchangeBinding>>> {
        let Some(cursor) = &mut self.exchange else {
            return Ok(None);
        };
        let agent = self.agent;
        cursor.check(agent, &self.identity.actor)?;
        let round = self.machine.rounds();
        if round == 0 {
            return Ok(None);
        }
        let policy = &agent.tool_policy;
        let prefix = &self.turn;
        if self.provider_attempt_ordinal != round
            || self.machine.calls_used() != prefix.tool_records.len() as u32
            || prefix.actor.as_ref() != Some(&self.identity.actor)
            || prefix.profile != self.identity.account_id
            || prefix.model != self.identity.model
            || prefix.answer.len() >= self.answer_limit
            || prefix
                .context_messages
                .iter()
                .any(|m| m.provider_context.is_some())
            || self.messages.iter().any(|m| m.provider_context.is_some())
            || !self.messages.ends_with(&prefix.context_messages)
            || prefix.tool_records.iter().any(|r| {
                r.authored.is_some()
                    || r.effect != ToolEffect::Read
                    || r.status != ToolStatus::Succeeded
                    || r.output.as_ref().is_none_or(|o| o.is_error || o.truncated)
                    || r.execution_site != policy.execution_site
                    || !cursor
                        .grants
                        .iter()
                        .any(|g| g.binding().name == r.call.name)
            })
        {
            return Err(INVALID);
        }
        OrderedMessages::new(&self.messages)?;
        let request = ModelRequest::new(&self.identity.model, &self.messages, &self.specs);
        let wire = self
            .active_selection
            .provider()
            .retry_projection(RetryKind::ToolRound, &request)
            .ok_or(Error::Unavailable(
                "provider cannot project exact exchange request",
            ))?;
        let mut hash = Sha256::new();
        hash.update(b"aw-direct-read-successor-v1\0");
        hash.update(wire);
        for grant in &cursor.grants {
            let b = grant.binding();
            let (_, version) = agent.tools.pinned_tool(&b.name).ok_or(INVALID)?;
            hash.update(version.contract_version().to_be_bytes());
            hash.update(version.implementation_revision().as_bytes());
            hash.update([0]);
            hash.update(b.registry_revision.to_be_bytes());
            hash.update(b.authority_revision.to_be_bytes());
            hash.update(b.name.as_bytes());
            hash.update([0]);
        }
        serde_json::to_writer(
            &mut hash,
            &(
                &self.identity,
                prefix,
                &self.messages,
                self.tool_declarations,
                policy.max_model_rounds,
                policy.max_tool_calls,
                policy.max_parallel_reads,
                policy.timeout,
                self.answer_limit,
            ),
        )
        .map_err(|_| INVALID)?;
        let reference = ExchangeRef {
            head: cursor.owner.head(self.id)?,
            scope: cursor.scope.clone(),
            turn: self.id,
            next_round: round + 1,
            next_ordinal: self.provider_attempt_ordinal + 1,
            projection: hash.finalize().into(),
        };
        self.active_selection.revalidate()?;
        let binding = match cursor.claimed.take() {
            Some(binding) => binding,
            None => {
                // A local veto still settles the live Turn. Only crossing the
                // durable seal boundary can leave a second claimant in play.
                cursor.pending = true;
                cursor
                    .owner
                    .seal(Successor {
                        reference: reference.clone(),
                        request,
                        identity: &self.identity,
                        declarations: self.tool_declarations,
                        prefix,
                        remaining_calls: policy.max_tool_calls - self.machine.calls_used(),
                        remaining_rounds: policy.max_model_rounds - round,
                        remaining_bytes: self.answer_limit - prefix.answer.len(),
                        deadline: self.deadline,
                    })
                    .await?
            }
        };
        if binding.reference() != &reference
            || Some(binding.incarnation()) != agent.journal_owner_incarnation()
            || agent.journal_scope()?.as_ref() != Some(&reference.scope)
        {
            return Err(INVALID);
        }
        cursor.check(agent, &self.identity.actor)?;
        Ok(Some(Box::new(binding)))
    }
}
