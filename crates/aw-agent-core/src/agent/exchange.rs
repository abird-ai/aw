//! Recovery of a verified group. An Actor requires its original active claim
//! in addition to the journal lease. Neither is inferred from history.
use super::*;
use journal::exchange::*;

// Dropping the future can lose a successful claim or admission ACK. Keep
// the Agent fenced until the owner proves refusal or returns a settled Turn.
struct Recovery<'a> {
    agent: &'a mut Agent,
    armed: bool,
}
impl Drop for Recovery<'_> {
    fn drop(&mut self) {
        self.agent.persistence_fault |= self.armed;
    }
}

impl Agent {
    pub(super) fn check_exchange(&self, selected: &ProviderSelection) -> Result<()> {
        let journal = self.journal.as_deref().ok_or(INVALID)?;
        if self.executor.is_some()
            || self.round_policy.is_some()
            || self.execution_binding.is_some()
            || self.execution_scope.is_some()
            || self.frozen_harness.is_some()
            || self.revision_policy.is_some()
            || !self.compaction.empty()
            || self.release.as_deref().is_some_and(|r| r.gates())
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
                "exchange requires a plain scoped local owner",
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
    pub(crate) async fn resume_reads<F, C: Future<Output = ()> + Send>(
        &mut self,
        expected: &Checkpoint,
        operation: &str,
        selected: &ProviderSelection,
        cancel: C,
        callbacks: (F, bool),
        managed: Option<(
            &dyn crate::control::AgentStepGate,
            &str,
            &input_history::Source,
        )>,
    ) -> Result<crate::Turn>
    where
        F: FnMut(&AgentEvent) -> Result<()> + Send,
    {
        self.check_exchange(selected)?;
        let input = match managed {
            None => None,
            Some((gate, ..)) => Some(
                gate.authority_segment(expected.turn)?
                    .ok_or(INVALID)?
                    .fingerprint,
            ),
        };
        if expected.input != input
            || expected.head == [0; 32]
            || expected.turn != self.next_turn_id()
            || self.journal_scope()?.as_ref() != Some(&expected.scope)
            || operation.is_empty()
            || operation.len() > 256
            || operation.chars().any(char::is_control)
        {
            return Err(INVALID);
        }
        let mut recovery = Recovery {
            agent: self,
            armed: false,
        };
        let owner = recovery
            .agent
            .journal
            .as_deref()
            .and_then(|j| j.exchanges())
            .ok_or(INVALID)?;
        if owner.head(expected.turn)? != expected.head {
            return Err(INVALID);
        }
        tokio::pin!(cancel);
        if futures_util::FutureExt::now_or_never(cancel.as_mut()).is_some() {
            return Err(Error::Cancelled);
        }
        recovery.armed = true;
        let claim = tokio::select! {
            biased;
            _ = cancel.as_mut() => Err(Error::Cancelled),
            result = owner.claim(expected, operation) => result,
        };
        let claim = claim.inspect_err(|error| {
            recovery.armed = !matches!(error, Error::Denied(_) | Error::Conflict(_));
        })?;
        match (managed, claim.segment.as_ref()) {
            (None, None) => {}
            (Some((gate, prompt, source)), Some(segment))
                if prompt == claim.prefix.prompt
                    && source == &claim.source
                    && gate.authority_segment(expected.turn)?.as_ref() == Some(segment) => {}
            _ => return Err(INVALID),
        }
        if claim.binding.reference() != expected
            || claim.binding.operation() != operation
            || recovery.agent.journal_owner_incarnation() != Some(claim.binding.incarnation())
            || claim
                .prefix
                .invocations
                .iter()
                .any(|i| &i.identity != selected.identity())
        {
            return Err(INVALID);
        }
        let input = (
            claim.prefix.prompt.clone(),
            claim.source.clone(),
            Some(Box::new(claim)),
        );
        let result = Box::pin(recovery.agent.generate_inner(
            selected,
            input,
            cancel,
            callbacks,
            managed.map(|(gate, ..)| gate),
            &TurnOptions::default(),
        ))
        .await;
        // A claimed Turn can also fail before the driver reaches admission.
        recovery.armed = result.is_err();
        result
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

/// A complete batch, not merely the last member of a parallel execution wave.
pub(super) struct ReadCut<'a> {
    pub agent: &'a Agent,
    pub prefix: &'a Turn,
    pub messages: &'a [Message],
    pub segment: Option<&'a AuthoritySegment>,
    pub declarations: ToolDeclarationEvidence,
    pub answer_limit: usize,
}

impl Cursor<'_> {
    fn reference(&self, cut: &ReadCut<'_>, prefix: &Turn) -> Result<Checkpoint> {
        let agent = cut.agent;
        let policy = &agent.tool_policy;
        let actor = prefix.actor.as_ref().ok_or(INVALID)?;
        self.check(agent, actor)?;
        let history = cut
            .messages
            .len()
            .checked_sub(cut.prefix.context_messages.len())
            .ok_or(INVALID)?;
        if !cut.messages.ends_with(&cut.prefix.context_messages)
            || cut.messages.iter().any(|m| m.provider_context.is_some())
            || cut
                .segment
                .is_some_and(|s| s.ordinal != 1 || s.boundary != AuthorityBoundaryKind::Input)
            || prefix.answer.len() >= cut.answer_limit
            || prefix
                .context_messages
                .iter()
                .map(Message::context_bytes)
                .sum::<usize>()
                > tool::MAX_TRACE_BYTES
            || prefix.invocations.is_empty()
            || prefix.invocations.len() >= policy.max_model_rounds as usize
            || prefix.invocations.len() >= crate::MAX_PROVIDER_ATTEMPTS_PER_TURN as usize
            || prefix.tool_records.len() > policy.max_tool_calls as usize
            || prefix.tool_records.iter().any(|r| {
                r.authored.is_some()
                    || r.effect != ToolEffect::Read
                    || r.status != ToolStatus::Succeeded
                    || r.output.as_ref().is_none_or(|o| o.is_error || o.truncated)
                    || r.execution_site != policy.execution_site
                    || !self.grants.iter().any(|g| g.binding().name == r.call.name)
            })
        {
            return Err(INVALID);
        }
        OrderedMessages::new(&prefix.context_messages)?;
        let mut hash = Sha256::new();
        hash.update(b"aw-completed-reads-v1\0");
        for grant in &self.grants {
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
                &cut.messages[..history],
                prefix,
                cut.segment,
                cut.declarations,
                policy.max_model_rounds,
                policy.max_tool_calls,
                policy.max_parallel_reads,
                policy.timeout,
                cut.answer_limit,
            ),
        )
        .map_err(|_| INVALID)?;
        let next = prefix.invocations.len() as u32 + 1;
        Ok(Checkpoint {
            head: self.owner.head(prefix.id)?,
            scope: self.scope.clone(),
            turn: prefix.id,
            input: cut.segment.map(|s| s.fingerprint),
            next_round: next,
            next_ordinal: next,
            projection: hash.finalize().into(),
        })
    }

    /// Only for enrolled journals, before publishing any part of the final wave.
    /// Factual receipts still survive an ineligible projection.
    pub(super) async fn complete(&mut self, cut: ReadCut<'_>, wave_start: usize) -> Result<()> {
        let mut prefix = cut.prefix.clone();
        for record in &prefix.tool_records[wave_start..] {
            let output = record.output.as_ref().ok_or(INVALID)?;
            prefix.context_messages.push(tool_result_message(
                prefix.id * 1024 + prefix.context_messages.len() as u64,
                &record.call,
                output,
            ));
        }
        if !prefix.answer.is_empty() {
            prefix.answer.push_str("\n\n");
        }
        let reference = match self.reference(&cut, &prefix) {
            Ok(reference) => reference,
            Err(_) => {
                return cut
                    .agent
                    .journal
                    .as_ref()
                    .ok_or(INVALID)?
                    .append(
                        prefix.id,
                        JournalEntry::ToolFinished {
                            record: prefix.tool_records.last().ok_or(INVALID)?.clone(),
                        },
                    )
                    .await
            }
        };
        let policy = &cut.agent.tool_policy;
        self.pending = true;
        let binding = self
            .owner
            .complete(CompletedReads {
                reference: reference.clone(),
                segment: cut.segment,
                identity: &prefix.invocations.last().ok_or(INVALID)?.identity,
                declarations: cut.declarations,
                prefix: &prefix,
                remaining_calls: policy.max_tool_calls - prefix.tool_records.len() as u32,
                remaining_rounds: policy.max_model_rounds - prefix.invocations.len() as u32,
                remaining_bytes: cut.answer_limit - prefix.answer.len(),
                deadline: self.deadline,
            })
            .await?;
        if binding.reference() != &reference
            || Some(binding.incarnation()) != cut.agent.journal_owner_incarnation()
        {
            return Err(INVALID);
        }
        self.claimed = Some(binding);
        Ok(())
    }
}

impl<F> services::Services<'_, F> {
    /// Recheck the completed work, not a speculative request, before admission.
    pub(super) fn successor(&mut self) -> Result<Option<Box<ExchangeBinding>>> {
        let cursor = self.exchange.as_mut().ok_or(INVALID)?;
        cursor.check(self.agent, &self.identity.actor)?;
        if self.machine.rounds() == 0 {
            return Ok(None);
        }
        let prefix = &self.turn;
        if self.provider_attempt_ordinal != self.machine.rounds()
            || self.machine.calls_used() != prefix.tool_records.len() as u32
            || prefix.actor.as_ref() != Some(&self.identity.actor)
            || prefix.profile != self.identity.account_id
            || prefix.model != self.identity.model
        {
            return Err(INVALID);
        }
        let binding = cursor.claimed.take().ok_or(INVALID)?;
        let cut = ReadCut {
            agent: self.agent,
            prefix,
            messages: &self.messages,
            segment: self.journaled_authority_segment.as_ref(),
            declarations: self.tool_declarations,
            answer_limit: self.answer_limit,
        };
        if binding.reference() != &cursor.reference(&cut, prefix)?
            || Some(binding.incarnation()) != self.agent.journal_owner_incarnation()
        {
            return Err(INVALID);
        }
        self.active_selection.revalidate()?;
        Ok(Some(Box::new(binding)))
    }
}
