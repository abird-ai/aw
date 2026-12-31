//! A new Attempt can disclose the original, fully settled Tool results to the
//! same model. It has no Tool execution step, even if the model asks again.
use super::*;

impl Agent {
    /// Request equality only. The owner authorizes disclosure independently.
    pub fn tool_retry_projection(&self, selected: &ProviderSelection, id: u64) -> Result<[u8; 32]> {
        let prior = self.failed_tool_turn(id)?;
        let mut messages = self.conversation.projected_prompt(&prior.prompt, 0, None)?;
        Self::append_tool_results(&mut messages, prior)?;
        self.tool_projection(selected, &messages, &self.tool_specs(), prior)
    }

    pub(super) fn failed_tool_turn(&self, id: u64) -> Result<&Turn> {
        self.turns()
            .last()
            .filter(|t| {
                t.id == id
                    && t.outcome == Outcome::Failed
                    && !t.needs_reconciliation
                    && t.invocations.split_last().is_some_and(|(last, earlier)| {
                        last.outcome == "not_dispatched"
                            && last.meta.is_none()
                            && earlier.iter().all(|i| {
                                matches!(i.outcome.as_str(), "response_received" | "not_dispatched")
                            })
                            && earlier
                                .iter()
                                .filter(|i| i.outcome == "response_received")
                                .count()
                                == t.context_messages
                                    .iter()
                                    .filter(|m| m.role == Role::Assistant)
                                    .count()
                    })
            })
            .ok_or(Error::Conflict(
                "Tool retry requires the latest refused model round",
            ))
    }

    pub(super) fn append_tool_results(messages: &mut Vec<Message>, prior: &Turn) -> Result<()> {
        for saved in prior.context_messages.iter().skip(1) {
            let id = messages
                .last()
                .and_then(|m| m.id.checked_add(1))
                .ok_or(Error::Protocol("missing Tool retry Input"))?;
            messages.push(Message {
                id,
                ..saved.clone()
            });
        }
        Conversation::check_message_budget(messages)?;
        validate_messages(messages)
    }

    pub(super) fn checkpoint_tools(specs: &[ToolSpec]) -> bool {
        !specs.is_empty()
            && specs
                .iter()
                .all(|s| ToolEffect::checkpoint_file(&s.name).as_ref() == Some(&s.effect))
    }

    // One response may propose several calls, and the same declaration
    // may be used in many rounds. Match the entire ordered public trace.
    pub(super) fn file_rounds(
        trace: &[Message],
        records: &[ToolRecord],
        specs: &[ToolSpec],
        current: bool,
    ) -> Option<usize> {
        let mut records = records.iter();
        let mut messages = trace.iter().peekable();
        let mut rounds = 0;
        while let Some(assistant) = messages.next() {
            if assistant.role != Role::Assistant
                || assistant.tool_calls.is_empty()
                || assistant.provider_context.is_some()
                || assistant.name.is_some()
                || assistant.tool_call_id.is_some()
            {
                return None;
            }
            rounds += 1;
            let superseded = records.as_slice().first()?.status == ToolStatus::Denied;
            for call in &assistant.tool_calls {
                let record = records.next()?;
                let output = record.checkpoint_output(superseded)?;
                let result = messages.next()?;
                if &record.call != call
                    || !specs
                        .iter()
                        .any(|s| s.name == call.name && s.effect == record.effect)
                    || result.role != Role::Tool
                    || !result.tool_calls.is_empty()
                    || result.provider_context.is_some()
                    || result.content != output.model_content()
                    || result.tool_call_id.as_ref() != Some(&call.id)
                    || result.name.as_ref() != Some(&call.name)
                {
                    return None;
                }
            }
            // Only the current attempt has Store proof for additional Inputs.
            if let Some(update) = messages.next_if(|m| m.role == Role::User) {
                if !current
                    || update.name.is_some()
                    || update.tool_call_id.is_some()
                    || !update.tool_calls.is_empty()
                    || update.provider_context.is_some()
                {
                    return None;
                }
            } else if superseded {
                return None;
            }
        }
        (rounds != 0 && records.next().is_none()).then_some(rounds)
    }

    pub(super) fn tool_projection(
        &self,
        selected: &ProviderSelection,
        messages: &[Message],
        specs: &[ToolSpec],
        turn: &Turn,
    ) -> Result<[u8; 32]> {
        let invalid = || Error::Denied("retry requires settled native file Tool results");
        let identity = selected.identity();
        let offset = messages
            .len()
            .checked_sub(turn.context_messages.len())
            .ok_or_else(invalid)?;
        if !Self::checkpoint_tools(specs)
            || turn.actor.as_ref() != Some(&identity.actor)
            || turn.context_messages.is_empty()
            || (self.tool_policy.max_tool_calls as usize) < turn.tool_records.len()
            || turn.answer.len() >= self.options.max_output_bytes
        {
            return Err(invalid());
        }
        let (opening, trace) = messages.split_at(offset + 1);
        self.require_retry_history(selected, opening, specs)?;
        let rounds =
            Self::file_rounds(trace, &turn.tool_records, specs, true).ok_or_else(invalid)?;
        if rounds >= self.tool_policy.max_model_rounds as usize
            || opening.last().map(|m| &m.content) != Some(&turn.prompt)
        {
            return Err(invalid());
        }
        // Keep the existing digest order for [read] and [edit, read]. Pin
        // every declaration, including those not yet called, exactly once.
        let mut digest = Sha256::new();
        digest.update(b"aw-native-tool-round-v1\0");
        for spec in specs.iter().rev() {
            let binding = self.permitted_tool_binding(&identity.actor, &spec.name)?;
            if binding.effect != spec.effect
                || binding.source != ToolSource::trusted_host()
                || binding.claim_route.is_some()
                || binding.execution_site != "local"
            {
                return Err(invalid());
            }
            digest.update(binding.registry_revision.to_be_bytes());
            digest.update(binding.authority_revision.to_be_bytes());
        }
        let scope = self.journal_scope()?.ok_or_else(invalid)?;
        let request = selected
            .provider()
            .retry_projection(
                crate::RetryKind::ToolRound,
                &crate::ModelRequest::new(&identity.model, messages, specs),
            )
            .ok_or(Error::Unavailable(
                "provider cannot project this Tool round",
            ))?;
        selected.revalidate()?;
        // Revisions constrain the projection, never restore a process-local grant.
        digest.update(request);
        serde_json::to_writer(
            &mut digest,
            &(
                identity,
                scope.session_id,
                scope.branch_id,
                turn.id,
                &turn.tool_records,
                ToolDeclarationEvidence::from_specs(specs)?,
                self.tool_policy.max_model_rounds,
                self.tool_policy.max_tool_calls,
            ),
        )
        .map_err(|_| Error::Protocol("cannot encode Tool retry evidence"))?;
        Ok(digest.finalize().into())
    }
}
