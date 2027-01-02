use super::*;

impl<F: FnMut(&AgentEvent) -> Result<()> + Send> Services<'_, F> {
    pub(super) async fn batch<C: Future<Output = ()> + Send>(
        &mut self,
        invalid: &[usize],
        mut cancel: Pin<&mut C>,
    ) -> Result<Step> {
        let agent = self.agent;
        let id = self.id;
        let step_gate = self.step_gate;
        let deadline = self.deadline;
        let Proposed {
            reply,
            assistant,
            invocation_context,
            all_declared,
            mut veto,
            remaining,
        } = self.proposal.take().ok_or(UNEXPECTED)?;
        let crate::Finish::Calls(original) = reply.finish() else {
            return Err(UNEXPECTED);
        };
        let calls = original.as_slice();
        if invalid.len() > calls.len() || invalid.iter().any(|&index| index >= calls.len()) {
            return Err(UNEXPECTED);
        }
        let round = self.machine.rounds() - 1;
        let current_round =
            agent
                .round_policy
                .as_deref()
                .zip(remaining)
                .map(|(policy, remaining_calls)| {
                    (
                        policy,
                        Round {
                            identity: &self.identity,
                            turn_id: id,
                            number: round + 1,
                            remaining_calls,
                            declarations: &self.specs,
                        },
                    )
                });
        let access = TurnAccess {
            agent,
            identity: &self.identity,
            input: &self.prompt,
            turn_id: id,
            admitted: true,
            gate: step_gate,
            segment: self.journaled_authority_segment.as_ref(),
            capture: None,
            round_tools: self.round_tools.as_ref(),
        };
        // Preflight the ENTIRE batch before any effect. Reject the
        // complete batch if one proposal is not permitted, malformed
        // or vetoed. Every original ID gets its own *no-effect*
        // denial record, so the model sees correctly paired errors
        // without a partial mutation or fabricated ToolStarted.
        let mut batch: Vec<Binding<'_>> = Vec::new();
        let mut denied = std::collections::BTreeMap::<String, &'static str>::new();
        let mut submissions = std::collections::BTreeSet::new();
        let mut revisions =
            std::collections::BTreeMap::<String, (ToolCall, ToolSource, ToolEffect)>::new();
        for (ordinal, call) in calls.iter().enumerate() {
            if veto.is_some() {
                break;
            }
            if !all_declared {
                if !self.specs.iter().any(|spec| spec.name == call.name) {
                    denied.insert(
                        call.id.clone(),
                        "Tool was not declared for this provider invocation",
                    );
                }
                continue;
            }
            if !agent.tools.allows_bound(
                &self.identity.actor,
                &agent.tool_policy,
                &call.name,
                step_gate,
            ) {
                denied.insert(call.id.clone(), "not granted or source unavailable");
                continue;
            }
            let registered = agent.tools.get(&call.name).ok_or(Error::Protocol(
                "registered tool disappeared before preflight",
            ))?;
            let tool = agent.tools.implementation(registered);
            let spec = &registered.spec;
            let component = match (&self.residence, tool.read_component()) {
                (Some(worker), Some(component)) => {
                    let Some(prepared) = controlled(
                        worker.prepare_read(
                            component,
                            &agent.binding_authority,
                            &self.identity.actor,
                            call,
                            step_gate,
                        ),
                        cancel.as_mut(),
                        deadline,
                    )
                    .await?
                    else {
                        denied.insert(call.id.clone(), INVALID_ARGUMENTS);
                        continue;
                    };
                    Some(prepared)
                }
                _ => None,
            };
            if (component.is_none() && invalid.contains(&ordinal))
                || if self.residence.is_some() {
                    tool.worker_preflight(&call.arguments).is_err()
                } else {
                    tool.validate(&call.arguments).is_err()
                }
            {
                denied.insert(call.id.clone(), INVALID_ARGUMENTS);
                continue;
            }
            let approval = controlled(
                access.dispatch(
                    &mut self.selection_reader,
                    Some(crate::tool::NativeToolDeclarations::Invocation(&self.specs)),
                    HookEvent::ToolCall {
                        call: call.clone(),
                        spec: spec.clone(),
                    },
                    None,
                ),
                cancel.as_mut(),
                deadline,
            )
            .await;
            let approved = match approval {
                Ok(event) => match event.tool_call() {
                    Ok(call) => call,
                    Err(_) => {
                        denied.insert(call.id.clone(), "invalid hook proposal");
                        continue;
                    }
                },
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(Error::Storage(_)) => {
                    return Err(Error::Storage(
                        "tool hook failed after a durable storage operation",
                    ))
                }
                Err(_) => {
                    denied.insert(call.id.clone(), "tool pre-effect hook denied");
                    continue;
                }
            };
            approved.validate_envelope()?;
            if approved.arguments != call.arguments {
                let source = agent
                    .tools
                    .source_of(&call.name)
                    .ok_or(Error::Denied("source disappeared before revision"))?;
                let permitted = agent.revision_policy.as_ref().is_some_and(|policy| {
                    crate::tool::check_revision_policy(
                        policy.as_ref(),
                        call,
                        &approved,
                        spec,
                        source,
                        &self.identity,
                    )
                    .is_ok()
                });
                if !permitted {
                    denied.insert(call.id.clone(), "host did not approve argument revision");
                    continue;
                }
                revisions.insert(
                    call.id.clone(),
                    (call.clone(), source.clone(), spec.effect.clone()),
                );
            }
            let valid = match &mut self.residence {
                Some(_) if component.is_some() && approved.arguments != call.arguments => {
                    controlled(
                        component
                            .as_ref()
                            .ok_or(UNEXPECTED)?
                            .validate(&approved.arguments),
                        cancel.as_mut(),
                        deadline,
                    )
                    .await?
                }
                Some(worker) if approved.arguments != call.arguments => {
                    controlled(worker.validate(&approved), cancel.as_mut(), deadline).await?
                }
                Some(_) => true,
                None => tool.validate(&approved.arguments).is_ok(),
            };
            if !valid
                || (self.residence.is_some() && tool.worker_preflight(&approved.arguments).is_err())
                || !agent.tools.allows_bound(
                    &self.identity.actor,
                    &agent.tool_policy,
                    &approved.name,
                    step_gate,
                )
            {
                denied.insert(call.id.clone(), "grant/schema changed during tool hook");
                continue;
            }
            let dispatch = match (component, registered.native_dispatch()?) {
                (Some(read), tool::NativeDispatch::Ordinary) => {
                    tool::NativeDispatch::Component(read)
                }
                (Some(_), _) => return Err(Error::Denied("independent Read contract changed")),
                (None, dispatch) => dispatch,
            };
            if let tool::NativeDispatch::Authored(scope) = &dispatch {
                if scope
                    .validate_for(&agent.binding_authority, &agent.tools, &approved.name)
                    .is_err()
                    || agent.journal.is_none()
                    || agent
                        .turn_hooks()
                        .iter()
                        .any(|hook| hook.wants_stage(HookStage::Tool))
                {
                    denied.insert(
                        call.id.clone(),
                        "authored Read scope or journal/hook boundary unavailable",
                    );
                    continue;
                }
            }
            #[cfg(feature = "realtime")]
            let dispatch =
                if spec.effect == ToolEffect::Write && crate::realtime::Guide::is(tool.as_ref()) {
                    let mark = self
                        .options
                        .generation::<crate::realtime::Timeline>()?
                        .filter(|_| approved.arguments == call.arguments)
                        .and_then(|cut| cut.prepare_mark(&approved.name, &approved.arguments).ok());
                    let Some(mark) = mark else {
                        denied.insert(call.id.clone(), "invalid or expired guide target");
                        continue;
                    };
                    tool::NativeDispatch::Guide(Arc::new(mark))
                } else {
                    dispatch
                };
            let dispatch = if self.family.is_some()
                && spec.effect == ToolEffect::Process
                && matches!(dispatch, tool::NativeDispatch::Ordinary)
            {
                match specialist::Prepared::bind(
                    agent,
                    &self.active_selection,
                    &approved,
                    tool.as_ref(),
                    self.residence
                        .as_deref()
                        .map(resident::Residence::grants)
                        .or(self.retry_grants.as_deref()),
                    |binding| {
                        batch.iter().all(|(.., dispatch)| match dispatch {
                            tool::NativeDispatch::Specialist(prior) => !prior.occupies(binding),
                            _ => true,
                        })
                    },
                ) {
                    Ok(Some(pinned)) => {
                        if let Some(key) = pinned.submission_key() {
                            if !submissions.insert(key) {
                                denied.insert(call.id.clone(), "duplicate single-use specialist");
                                continue;
                            }
                        }
                        if let Some(handlers) = agent.lifecycle().filter(|r| r.starts_children()) {
                            controlled(
                                access.check(&mut self.selection_reader),
                                cancel.as_mut(),
                                deadline,
                            )
                            .await?;
                            access.check_tool(&approved.name, None)?;
                            if handlers
                                .start_child(HookContext::new(id, &self.identity), &approved, spec)
                                .is_err()
                            {
                                denied.insert(call.id.clone(), "specialist request withheld");
                                continue;
                            }
                        }
                        tool::NativeDispatch::Specialist(pinned)
                    }
                    Ok(None) => dispatch,
                    Err(_) => {
                        denied.insert(call.id.clone(), "specialist binding unavailable");
                        continue;
                    }
                }
            } else {
                dispatch
            };
            batch.push((approved, tool, spec, dispatch));
        }
        // Only a fully authorized revision needs a second whole-group
        // decision. Unchanged proposals borrow the provider batch above.
        if denied.is_empty() && !revisions.is_empty() {
            if let Some((policy, entry)) = current_round {
                let effective = batch
                    .iter()
                    .map(|(call, ..)| call.clone())
                    .collect::<Vec<_>>();
                veto = crate::CallBatch::try_from(effective)
                    .and_then(|group| entry.check(policy, Proposal::Calls(&group)))
                    .err();
            }
        }
        if veto.is_some() || !denied.is_empty() {
            self.portable_trace
                .push(portable_step(self.machine.reject_batch())?);
            // Assistant is an ORIGINAL immutable provider proposal.
            // A denial cannot rewrite or delete its tool-call IDs.
            self.messages.push(assistant.clone());
            self.turn.context_messages.push(assistant);
            for call in calls {
                let reason = denied.get(&call.id).copied();
                let output =
                    denied_output(reason.unwrap_or("entire batch rejected before any effect"));
                let record = ToolRecord {
                    authored: None,
                    call: call.clone(),
                    effect: agent
                        .tools
                        .effect_of(&call.name)
                        .cloned()
                        .unwrap_or(ToolEffect::Unknown),
                    execution_site: agent.tool_policy.execution_site.clone(),
                    status: ToolStatus::Denied,
                    output: Some(output.clone()),
                };
                if let Some(j) = &agent.journal {
                    controlled(
                        j.append(
                            id,
                            JournalEntry::ToolDenied {
                                record: record.clone(),
                            },
                        ),
                        cancel.as_mut(),
                        deadline,
                    )
                    .await?;
                }
                self.portable_trace
                    .push(portable_step(self.machine.denial_recorded(&call.id))?);
                self.turn.tool_records.push(record.clone());
                let _ = notify(
                    &self.sender,
                    &mut self.on_event,
                    AgentEvent::ToolFinished {
                        turn_id: id,
                        record,
                    },
                );
                let message = tool_result_message(
                    id * 1024 + self.turn.context_messages.len() as u64,
                    call,
                    &output,
                );
                self.turn.context_messages.push(message.clone());
                self.messages.push(message);
            }
            agent.batch_finished(id, round + 1, calls.len());
            if let Some(error) = veto {
                return Err(error);
            }
            return Ok(Step::Denied);
        }
        if let Some(gate) = step_gate {
            // This is the last safe point before any ToolRevised or
            // ToolStarted intent. A same-Turn steer may supersede the
            // provider's complete old proposal without executing it.
            controlled(
                gate.checkpoint(
                    id,
                    round + 1,
                    crate::control::AgentGatePoint::BeforeToolBatch,
                ),
                cancel.as_mut(),
                deadline,
            )
            .await?;
            if let Some(update) = gate.take_authority_update(
                id,
                round + 1,
                crate::control::AgentGatePoint::BeforeToolBatch,
            )? {
                update.segment.validate()?;
                let current = gate.authority_segment(id)?.ok_or(Error::Conflict(
                    "same-Turn authority update lost its current AuthoritySegment",
                ))?;
                if current != update.segment {
                    return Err(Error::Conflict(
                        "same-Turn authority-update segment changed before journal admission",
                    ));
                }
                if self.journaled_authority_segment.as_ref() != Some(&current) {
                    if let Some(journal) = &agent.journal {
                        journal
                            .append(
                                id,
                                JournalEntry::AuthoritySegmentStarted {
                                    segment: current.clone(),
                                },
                            )
                            .await?;
                    }
                    self.journaled_authority_segment = Some(current);
                }

                self.portable_trace
                    .push(portable_step(self.machine.reject_batch())?);
                self.messages.push(assistant.clone());
                self.turn.context_messages.push(assistant.clone());
                for call in calls {
                    let output = ToolOutput::error(ToolRecord::SUPERSEDED);
                    let record = ToolRecord {
                        authored: None,
                        call: call.clone(),
                        effect: agent
                            .tools
                            .effect_of(&call.name)
                            .cloned()
                            .unwrap_or(ToolEffect::Unknown),
                        execution_site: agent.tool_policy.execution_site.clone(),
                        status: ToolStatus::Denied,
                        output: Some(output.clone()),
                    };
                    if let Some(journal) = &agent.journal {
                        controlled(
                            journal.append(
                                id,
                                JournalEntry::ToolDenied {
                                    record: record.clone(),
                                },
                            ),
                            cancel.as_mut(),
                            deadline,
                        )
                        .await?;
                    }
                    self.portable_trace
                        .push(portable_step(self.machine.denial_recorded(&call.id))?);
                    self.turn.tool_records.push(record.clone());
                    let _ = notify(
                        &self.sender,
                        &mut self.on_event,
                        AgentEvent::ToolFinished {
                            turn_id: id,
                            record,
                        },
                    );
                    let result = tool_result_message(
                        id * 1024 + self.turn.context_messages.len() as u64,
                        call,
                        &output,
                    );
                    self.turn.context_messages.push(result.clone());
                    self.messages.push(result);
                }
                agent.batch_finished(id, round + 1, calls.len());
                record_input(
                    &mut self.sources,
                    id,
                    self.turn.context_messages.len(),
                    gate,
                    &update.segment,
                );
                let steering = Message::text(
                    id * 1024 + self.turn.context_messages.len() as u64,
                    Role::User,
                    update.input,
                );
                self.turn.context_messages.push(steering.clone());
                self.messages.push(steering);
                return Ok(Step::Denied);
            }
        }
        // All revisions are authorized by an independent trusted
        // host policy, and their exact original + revised proposals,
        // source epoch and effect commit BEFORE tool batch admission.
        // The provider-visible Assistant retains its original call.
        for (effective, _, spec, _) in &batch {
            if let Some((original, source, effect)) = revisions.get(&effective.id) {
                self.selection_reader.revalidate()?;
                agent.revalidate_tool_revision(
                    RevisionEvidence {
                        original,
                        revised: effective,
                        spec,
                        source,
                        effect,
                    },
                    &self.identity,
                    step_gate,
                )?;
                if let Some(j) = &agent.journal {
                    controlled(
                        j.append(
                            id,
                            JournalEntry::ToolRevised {
                                original: original.clone(),
                                revised: effective.clone(),
                                source_id: source.id.clone(),
                                source_kind: format!("{:?}", source.kind).to_lowercase(),
                                source_epoch: source.epoch,
                                effect: effect.clone(),
                            },
                        ),
                        cancel.as_mut(),
                        deadline,
                    )
                    .await?;
                }
            }
        }
        let proposed_bytes = assistant.context_bytes();
        // Reserve actual bounded capacity, rather than assuming every
        // result will fill its absolute 128KiB output allowance.
        // For large model-selected batches, apportion the available
        // model and trace context evenly. Each result is subsequently
        // truncated explicitly before it is journaled and disclosed.
        let context_used = self
            .messages
            .iter()
            .map(Message::context_bytes)
            .sum::<usize>()
            .saturating_add(proposed_bytes);
        let trace_used = self
            .turn
            .context_messages
            .iter()
            .map(Message::context_bytes)
            .sum::<usize>()
            .saturating_add(proposed_bytes);
        let fair_tool_output_bytes = per_tool_result_fair_share(
            limits::MAX_CONTEXT_BYTES.saturating_sub(context_used),
            tool::MAX_TRACE_BYTES.saturating_sub(trace_used),
            batch.len(),
        )?;
        self.portable_trace
            .push(portable_step(self.machine.admit_batch())?);
        self.messages.push(assistant.clone());
        self.turn.context_messages.push(assistant);
        let count = batch.len();
        self.admitted = Some(Admitted {
            invocation_context,
            batch,
            revisions,
            fair_tool_output_bytes,
            expected: 0,
        });
        Ok(Step::Granted { count })
    }
}
