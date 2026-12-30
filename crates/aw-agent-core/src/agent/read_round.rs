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
                    && t.invocations.split_last().is_some_and(|(last, paid)| {
                        last.outcome == "not_dispatched"
                            && paid.len() == t.tool_records.len()
                            && paid.iter().all(|i| i.outcome == "response_received")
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
        let read = |s: &ToolSpec| s.name == "read" && s.effect == ToolEffect::Read;
        match specs {
            [one] => read(one),
            [edit, one] => read(one) && edit.name == "edit" && edit.effect == ToolEffect::Write,
            _ => false,
        }
    }

    pub(super) fn tool_projection(
        &self,
        selected: &ProviderSelection,
        messages: &[Message],
        specs: &[ToolSpec],
        turn: &Turn,
    ) -> Result<[u8; 32]> {
        let invalid = || Error::Denied("retry requires a settled native Read or Read then Edit");
        let identity = selected.identity();
        let count = turn.tool_records.len();
        if !Self::checkpoint_tools(specs)
            || count != specs.len()
            || turn.actor.as_ref() != Some(&identity.actor)
            || !turn.answer.is_empty()
            || turn.context_messages.len() != count * 2 + 1
            || messages.len() <= count * 2
            || self.tool_policy.max_model_rounds as usize <= count
            || (self.tool_policy.max_tool_calls as usize) < count
        {
            return Err(invalid());
        }
        let (opening, trace) = messages.split_at(messages.len() - count * 2);
        self.require_plain_retry(selected, opening)?;
        if opening.last().map(|m| &m.content) != Some(&turn.prompt) {
            return Err(invalid());
        }
        // Declarations are sorted by name; only the serial execution order
        // Read, then optionally Edit, has an audited resume boundary.
        let mut digest = Sha256::new();
        digest.update(b"aw-native-tool-round-v1\0");
        for ((record, [assistant, result]), spec) in turn
            .tool_records
            .iter()
            .zip(trace.as_chunks::<2>().0)
            .zip(specs.iter().rev())
        {
            let binding = self.permitted_tool_binding(&identity.actor, &spec.name)?;
            let output = record.output.as_ref().ok_or_else(invalid)?;
            if record.call.name != spec.name
                || record.effect != spec.effect
                || binding.effect != spec.effect
                || binding.source != ToolSource::trusted_host()
                || binding.claim_route.is_some()
                || binding.execution_site != record.execution_site
                || record.execution_site != "local"
                || record.authored.is_some()
                || record.status != ToolStatus::Succeeded
                || output.truncated
                || output.is_error
                || assistant.role != Role::Assistant
                || !assistant.content.is_empty()
                || assistant.tool_calls != std::slice::from_ref(&record.call)
                || assistant.provider_context.is_some()
                || result.provider_context.is_some()
                || result.role != Role::Tool
                || result.content != output.content
                || result.tool_call_id.as_ref() != Some(&record.call.id)
                || result.name.as_ref() != Some(&record.call.name)
            {
                return Err(invalid());
            }
            digest.update(binding.registry_revision.to_be_bytes());
            digest.update(binding.authority_revision.to_be_bytes());
        }
        let scope = self.journal_scope()?.ok_or_else(invalid)?;
        let request = selected
            .provider()
            .round_retry_projection(&identity.model, messages, specs)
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
