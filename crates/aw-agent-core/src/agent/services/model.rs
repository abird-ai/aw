use super::*;

impl<F: FnMut(&AgentEvent) -> Result<()> + Send> Services<'_, F> {
    pub(super) async fn model<C: Future<Output = ()> + Send>(
        &mut self,
        requested: u64,
        number: u32,
        mut cancel: Pin<&mut C>,
    ) -> Result<Step> {
        let agent = self.agent;
        let id = self.id;
        let step_gate = self.step_gate;
        let deadline = self.deadline;
        let options = self.options;
        let prior = self.prior;
        if requested != id
            || self.machine.phase() != Phase::ReadyModel
            || number != self.machine.rounds() + 1
            || number > agent.tool_policy.max_model_rounds
        {
            return Err(UNEXPECTED);
        }
        let round = number - 1;
        let mut refresh_offer = round > 0;
        if let Some(gate) = step_gate {
            // Prior effects have already been factually receipted.
            // Cancelled here means a settled interrupted Turn, never
            // replay or a fabricated tool result.
            controlled(
                gate.checkpoint(id, round + 1, crate::control::AgentGatePoint::BeforeModel),
                cancel.as_mut(),
                deadline,
            )
            .await?;
            if let Some(update) = gate.take_authority_update(
                id,
                round + 1,
                crate::control::AgentGatePoint::BeforeModel,
            )? {
                if prior.is_some() || self.exchange.is_some() {
                    return Err(Error::Denied("cannot steer a saved Tool projection"));
                }
                update.segment.validate()?;
                if update.input.is_empty() || update.input.len() > crate::limits::MAX_PROMPT_BYTES {
                    return Err(Error::Denied("same-Turn authority-update input is invalid"));
                }
                refresh_offer |= agent.round_policy.is_some();
                record_input(
                    &mut self.sources,
                    id,
                    self.turn.context_messages.len(),
                    gate,
                    &update.segment,
                );
                let message = Message::text(
                    id * 1024 + self.turn.context_messages.len() as u64,
                    Role::User,
                    update.input,
                );
                self.turn.context_messages.push(message.clone());
                self.messages.push(message);
            }
            if let Some(segment) = gate.authority_segment(id)? {
                segment.validate()?;
                if self.exchange.is_some()
                    && (segment.ordinal != 1
                        || segment.boundary != AuthorityBoundaryKind::Input
                        || self
                            .journaled_authority_segment
                            .as_ref()
                            .is_some_and(|original| original != &segment))
                {
                    return Err(journal::exchange::INVALID);
                }
                if let Some(evidence) = segment.evidence.as_ref() {
                    evidence.validate()?;
                    match evidence.identity.as_ref() {
                        Some(expected) if expected != &self.identity => {
                            if !options.is_empty() {
                                return Err(Error::Denied(
                                    "Turn options require the admitted provider identity",
                                ));
                            }
                            agent.require_unfrozen_harness()?;
                            let next = agent.default_pool.select(
                                &expected.actor,
                                &expected.account_id,
                                &expected.model,
                            )?;
                            next.revalidate()?;
                            if next.identity() != expected {
                                return Err(Error::Denied(
                                    "AuthoritySegment provider identity is no longer current",
                                ));
                            }
                            evidence.validate_identity(next.identity())?;
                            if let Some(handlers) = agent.lifecycle() {
                                handlers.switch(HookContext::new(id, &self.identity), expected)?;
                                next.revalidate()?;
                            }
                            self.active_selection = next;
                            self.identity = expected.clone();
                            self.selection_reader = self.active_selection.reader()?;
                            self.sink_reader = self.active_selection.reader()?;

                            let projection_input = self
                                .turn
                                .context_messages
                                .iter()
                                .rev()
                                .find(|message| message.role == Role::User)
                                .map(|message| message.content.clone())
                                .unwrap_or_else(|| self.prompt.clone());
                            self.tool_checks =
                                self.active_selection.preflight_turn_options(options)?;
                            let rebuilt = agent
                                .prepare_provider_projection(
                                    &self.active_selection,
                                    (self.tool_checks, options),
                                    &projection_input,
                                    Some((&self.turn.context_messages, &self.initial_context)),
                                    &self.machine,
                                    step_gate,
                                )
                                .await?;
                            self.messages = rebuilt.messages;
                            self.specs = rebuilt.specs;
                            self.round_tools = rebuilt.round_tools;
                            self.tool_declarations = rebuilt.tool_declarations;
                            if let Some(handlers) = agent.lifecycle() {
                                handlers.fact(crate::hooks::Fact::Switched(&self.identity));
                            }
                            refresh_offer = false;
                        }
                        Some(_) => evidence.validate_identity(&self.identity)?,
                        None if evidence.actor != self.identity.actor => {
                            return Err(Error::Denied(
                                "cross-participant AuthoritySegment lacks exact provider identity",
                            ));
                        }
                        None => evidence.validate_identity(&self.identity)?,
                    }
                }
                if self.journaled_authority_segment.as_ref() != Some(&segment) {
                    if let Some(journal) = &agent.journal {
                        journal
                            .append(
                                id,
                                JournalEntry::AuthoritySegmentStarted {
                                    segment: segment.clone(),
                                },
                            )
                            .await?;
                    }
                    self.journaled_authority_segment = Some(segment);
                }
            }
        }
        if let (Some(tools), Some(policy)) = (&mut self.round_tools, agent.round_policy.as_deref())
        {
            // Admission prepared round one. Steering or a revoked grant can
            // invalidate that offer before the first model checkpoint.
            refresh_offer = refresh_offer
                || self.specs.iter().any(|spec| {
                    !agent.tools.allows_bound(
                        &self.identity.actor,
                        &agent.tool_policy,
                        &spec.name,
                        step_gate,
                    )
                });
            if refresh_offer
                && tools.narrow(
                    agent,
                    policy,
                    &self.machine,
                    &self.identity,
                    &mut self.specs,
                    step_gate,
                )?
            {
                self.tool_declarations = Agent::declaration_evidence(
                    &self.active_selection,
                    self.tool_checks,
                    &self.specs,
                )?;
            }
        }
        if refresh_offer {
            // Even a denied proposal adds a call and result to history.
            self.tool_checks.check_input(&self.messages, &self.specs)?;
        }
        let binding = if self.exchange.is_some() {
            self.successor()?
        } else {
            None
        };
        let current_round = agent.round_policy.as_deref().map(|policy| {
            (
                policy,
                agent.next_round(&self.machine, &self.identity, &self.specs),
            )
        });
        self.portable_trace
            .push(portable_step(self.machine.begin_model())?);
        debug_assert_eq!(self.machine.rounds(), round + 1);
        self.selection_reader.revalidate()?;
        validate_messages(&self.messages)?;
        #[cfg(feature = "prompt-image")]
        if options.has_input_parts() {
            options.projected_user_message(id, &self.messages)?;
        }
        // A model ROUND has one context, but can have more than one
        // distinct journaled PROVIDER attempt only when an adapter
        // positively attests no request was ever dispatched. Generic
        // Transport/HTTP/Timeout/stream errors are never replayed.
        let mut invocation_context = crate::InvocationContext {
            purpose: Default::default(),
            scope: match &agent.journal {
                Some(j) => j.invocation_scope()?,
                None => None,
            },
            turn_id: id,
            ordinal: 0,
            identity: self.identity.clone(),
        };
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
        let round_start = self.turn.answer.len();
        let mut extra_used = 0u8;
        let mut opening_refusal = None;
        let (mut reply, content) = loop {
            if self.provider_attempt_ordinal >= crate::MAX_PROVIDER_ATTEMPTS_PER_TURN {
                return Err(Error::Limit(
                    "bounded provider-attempt limit reached; no hidden retry",
                ));
            }
            self.provider_attempt_ordinal += 1;
            invocation_context.ordinal = self.provider_attempt_ordinal;
            let resident_grants = self.residence.as_deref().map(resident::Residence::grants);
            let grants = resident_grants.or(self.retry_grants.as_deref());
            let tool_disclosure = if let Some(prior) = prior {
                Some(access.retry_disclosure(
                    invocation_context.scope.as_ref(),
                    grants,
                    &self.specs,
                    &prior.tool_records,
                )?)
            } else if extra_used != 0 && !self.turn.tool_records.is_empty() {
                Some(access.retry_disclosure(
                    invocation_context.scope.as_ref(),
                    grants,
                    &self.specs,
                    &self.turn.tool_records,
                )?)
            } else if agent.request_journal.is_some()
                || self.exchange.is_some()
                || resident_grants.is_some()
                || self.family.is_some()
                || (self.round_tools.is_some() && !self.specs.is_empty())
            {
                Some(ToolDisclosure {
                    access: &access,
                    scope: invocation_context.scope.as_ref(),
                    specs: &self.specs,
                    grants: if self.family.is_some() {
                        grants
                    } else {
                        resident_grants
                    },
                })
            } else {
                None
            };
            self.selection_reader.revalidate()?;
            let remaining = self.answer_limit.saturating_sub(self.turn.answer.len());
            if let Some(handlers) = agent.release.as_deref().filter(|r| r.prepares()) {
                controlled(
                    access.check(&mut self.selection_reader),
                    cancel.as_mut(),
                    deadline,
                )
                .await?;
                handlers.prepare(&invocation_context, options)?;
                controlled(
                    access.check(&mut self.selection_reader),
                    cancel.as_mut(),
                    deadline,
                )
                .await?;
                if Instant::now() >= deadline {
                    return Err(Error::Timeout);
                }
                if futures_util::FutureExt::now_or_never(cancel.as_mut()).is_some() {
                    return Err(Error::Cancelled);
                }
            }
            if let Some(family) = &self.family {
                specialist::Family::attempt(family, agent.lineage.as_deref())?;
            }
            let request = crate::ModelRequest::for_attempt(
                &invocation_context,
                &self.messages,
                &self.specs,
                options,
            );
            if let Some(j) = &agent.journal {
                let mut admission_record = None;
                if let Some(segment) = self.journaled_authority_segment.as_ref() {
                    let admission = ModelInvocationAdmission::for_attempt(
                        id,
                        invocation_context.ordinal,
                        &self.identity,
                        segment,
                        self.tool_declarations,
                    )?;
                    if binding.is_some() {
                        // No stray admission from an old writer racing the exclusive claim.
                        admission_record = Some(Box::new(admission));
                    } else {
                        j.append(id, JournalEntry::ModelInvocationAdmitted { admission })
                            .await?;
                    }
                }
                // Recompute after the checkpoint and for every pre-dispatch
                // attempt. Never carry an opening proof across a steer.
                let projection = if let Some(prior) = prior {
                    Some(agent.tool_projection(
                        &self.active_selection,
                        &self.messages,
                        &self.specs,
                        prior,
                    )?)
                } else if self.project_tools
                    && round != 0
                    && access
                        .retry_disclosure(
                            invocation_context.scope.as_ref(),
                            grants,
                            &self.specs,
                            &self.turn.tool_records,
                        )
                        .is_ok()
                {
                    agent
                        .tool_projection(
                            &self.active_selection,
                            &self.messages,
                            &self.specs,
                            &self.turn,
                        )
                        .ok()
                } else if self.project_retry && self.turn.context_messages.len() == 1 {
                    agent
                        .retry_projection_for_messages(&self.active_selection, &self.messages)
                        .ok()
                } else {
                    None
                };
                let mut start = InvocationStart::new(
                    invocation_context.ordinal,
                    self.identity.clone(),
                    Some(self.tool_declarations),
                )?
                .with_retry_projection(projection);
                start.exchange = binding.clone();
                start.managed_admission = admission_record;
                let refusal = opening_refusal.take();
                if refusal.is_some() {
                    let prior = self
                        .turn
                        .invocations
                        .last()
                        .ok_or(Error::Protocol("opening retry lacks its settled refusal"))?;
                    start = start.after_opening_refusal(prior)?;
                }
                let admission = if let Some(binding) = &agent.request_journal {
                    if self.messages.iter().any(|m| m.provider_context.is_some())
                        || agent.compaction.has_window()
                        || self
                            .active_selection
                            .provider()
                            .delegated_binding()
                            .is_some()
                    {
                        return Err(Error::Unavailable(
                            "request admission cannot disclose private continuation",
                        ));
                    }
                    controlled(
                        access.check(&mut self.selection_reader),
                        cancel.as_mut(),
                        deadline,
                    )
                    .await?;
                    tool_disclosure
                        .as_ref()
                        .ok_or(Error::Denied("missing request disclosure"))?
                        .revalidate()?;
                    binding.check(&invocation_context)?;
                    // Even immediately ready validators can run past the deadline or signal Stop.
                    if Instant::now() >= deadline {
                        return Err(Error::Timeout);
                    }
                    if futures_util::FutureExt::now_or_never(cancel.as_mut()).is_some() {
                        return Err(Error::Cancelled);
                    }
                    // Like start_invocation, do not abandon a possibly committed reservation on Stop.
                    binding
                        .journal
                        .start_planned_invocation(crate::InvocationPlan {
                            start,
                            context: &invocation_context,
                            request: &request,
                            remaining,
                        })
                        .await?
                } else {
                    j.start_invocation(id, start).await?
                };
                if let JournalAppend::DeferredByBudget(block) = admission {
                    let Some(refusal) = refusal else {
                        return Err(block);
                    };
                    // Settle the actual refusal; show both reasons.
                    self.turn.error = Some(format!("{refusal}; {block}"));
                    return Err(refusal);
                }
            }
            if let Some(cursor) = &mut self.exchange {
                cursor.pending = false;
            }
            if let Some(handlers) = agent.lifecycle() {
                handlers.fact(crate::hooks::Fact::Admitted(&invocation_context));
            }
            let mut sink = |text: &str| -> Result<()> {
                self.sink_reader.revalidate()?;
                self.turn.answer.push_str(text);
                if self.emit_deltas {
                    notify(
                        &self.sender,
                        &mut self.on_event,
                        AgentEvent::Delta {
                            turn_id: id,
                            text: text.into(),
                        },
                    )?;
                }
                Ok(())
            };
            let mut output = ModelOutput::for_agent(&mut sink, options.output, remaining);
            let generated = controlled(
                async {
                    access.check(&mut self.selection_reader).await?;
                    let window = agent.compaction_window(&self.active_selection)?;
                    if let Some(disclosure) = &tool_disclosure {
                        disclosure.revalidate()?;
                    }
                    if let Some(cursor) = &self.exchange {
                        cursor.validate_dispatch(agent, &invocation_context, binding.as_deref())?;
                    }
                    if let Some(owner) = &agent.request_journal {
                        owner.check(&invocation_context)?;
                    }
                    #[cfg(feature = "realtime")]
                    let timeline = request.timeline();
                    #[cfg(feature = "realtime")]
                    if let Some(timeline) = timeline {
                        timeline.check(&self.active_selection)?;
                    }
                    let call = crate::ModelCall::admitted(
                        crate::provider::AdmittedInvocation {
                            context: &invocation_context,
                            selected: &self.active_selection,
                            agent,
                            window,
                            exchange: self
                                .exchange
                                .as_deref()
                                .map(|cursor| (cursor, binding.as_deref())),
                            #[cfg(feature = "realtime")]
                            timeline,
                            tool_disclosure: tool_disclosure.as_ref(),
                        },
                        request,
                    );
                    if let Some(lineage) = &agent.lineage {
                        lineage.entered(&invocation_context);
                    }
                    self.active_selection
                        .provider()
                        .invoke(call, &mut output)
                        .await
                },
                cancel.as_mut(),
                deadline,
            )
            .await;
            let (content, sink_fault) = output.finish(&generated);
            let undisbursed = matches!(generated, Err(Error::BeforeDispatch(_)))
                && content.is_empty()
                && sink_fault.is_none();
            let record = InvocationRecord {
                ordinal: invocation_context.ordinal,
                identity: self.identity.clone(),
                tool_declarations: Some(self.tool_declarations),
                meta: generated.as_ref().ok().map(crate::ModelReply::meta),
                outcome: if sink_fault.is_some() {
                    "stream_rejected"
                } else if undisbursed {
                    "not_dispatched"
                } else if generated.is_ok() {
                    "response_received"
                } else {
                    "failed_or_cancelled"
                }
                .into(),
                usage_verified: false,
            };
            if let Some(lineage) = &agent.lineage {
                lineage.record(&record);
            }
            self.turn.invocations.push(record.clone());
            if let Some(j) = &agent.journal {
                j.append(
                    id,
                    JournalEntry::InvocationFinished {
                        record: record.clone(),
                    },
                )
                .await?;
            }
            let _ = notify(
                &self.sender,
                &mut self.on_event,
                AgentEvent::InvocationFinished {
                    turn_id: id,
                    record,
                },
            );
            if let Some(error) = sink_fault {
                return Err(error);
            }
            self.selection_reader.revalidate()?;
            if let Err(ref error) = generated {
                if prior.is_none()
                    && agent.options.retry.allow(
                        error,
                        !content.is_empty(),
                        extra_used,
                        self.provider_attempt_ordinal,
                    )
                {
                    // The previous durable attempt has been fully
                    // settled above; a fresh unique ordinal makes any
                    // opted-in safe retry auditable, with no tool
                    // replay, different account/model or silent cost.
                    extra_used += 1;
                    let ms = crate::retry::backoff_ms(
                        agent.options.retry.initial_delay_ms.into(),
                        60_000,
                        extra_used.into(),
                    );
                    if ms != 0 {
                        controlled(
                            async {
                                tokio::time::sleep(Duration::from_millis(ms)).await;
                                Ok(())
                            },
                            cancel.as_mut(),
                            deadline,
                        )
                        .await?;
                    }
                    if Instant::now() >= deadline {
                        return Err(Error::Timeout);
                    }
                    if undisbursed
                        && round == 0
                        && self.turn.context_messages.len() == 1
                        && options.is_empty()
                    {
                        opening_refusal = generated.err();
                    }
                    continue;
                }
            }
            break (generated?, content);
        };
        self.turn.meta = Some(reply.meta());
        let mut assistant = Message::text(
            id * 1024 + self.turn.context_messages.len() as u64,
            Role::Assistant,
            &self.turn.answer[round_start..],
        );
        assistant.tool_calls = reply.tool_calls().to_vec();
        if let Some(j) = &agent.journal {
            j.append(
                id,
                JournalEntry::Assistant {
                    message: assistant.clone(),
                },
            )
            .await?;
        }
        // Private continuation belongs only to the live message.
        assistant.provider_context = reply.provider_context.take();
        if !matches!(reply.finish(), crate::Finish::Calls(_)) {
            let complete = matches!(reply.finish(), crate::Finish::Answer);
            #[cfg(feature = "structured-output")]
            if let Some(schema) = &options.output_schema {
                // Tool-round progress is outside the final JSON value.
                self.turn.answer.clone_from(&assistant.content);
                if complete {
                    if let Err(error) = schema.parse_answer(&self.turn.answer) {
                        self.turn.context_messages.push(assistant);
                        return Err(error);
                    }
                }
            }
            self.turn.context_messages.push(assistant);
            let accepted = complete && content.satisfies(options.output);
            if accepted {
                if let Some((policy, entry)) = current_round {
                    entry.check(policy, Proposal::Final)?;
                }
                if let Some(release) = agent.release.as_ref().filter(|r| r.reviews()) {
                    if futures_util::FutureExt::now_or_never(cancel.as_mut()).is_some() {
                        return Err(Error::Cancelled);
                    }
                    self.selection_reader.revalidate()?;
                    release.check(HookContext::new(id, &self.identity), &self.turn.answer)?;
                    self.selection_reader.revalidate()?;
                    if futures_util::FutureExt::now_or_never(cancel.as_mut()).is_some() {
                        return Err(Error::Cancelled);
                    }
                    if Instant::now() >= deadline {
                        return Err(Error::Timeout);
                    }
                }
                self.turn.outcome = Outcome::Completed;
            } else {
                self.turn.outcome = Outcome::Incomplete;
                self.turn.error = Some(
                    match reply.finish() {
                        crate::Finish::Refused if options.output_schema().is_some() => {
                            "provider refused the requested structured answer"
                        }
                        crate::Finish::Refused => "provider refused the requested answer",
                        crate::Finish::Incomplete => "provider returned an incomplete response",
                        _ => "provider did not complete the requested answer",
                    }
                    .into(),
                );
            }
            if options.output.is_text() {
                self.portable_trace.push(portable_step(
                    self.machine.complete_text(complete, !content.is_empty()),
                )?);
            } else {
                portable_step(self.machine.complete_content(accepted))?;
            }
            if accepted {
                self.final_content = content;
            }
            return Ok(Step::Terminal {
                turn: self
                    .residence
                    .is_some()
                    .then(|| Box::new(self.turn.clone())),
            });
        }
        if content.has_media() {
            return Err(Error::Protocol("media in a tool round cannot be replayed"));
        }
        if prior.is_some() {
            return Err(Error::Denied(
                "saved Tool round permits an answer only; no Tool was run",
            ));
        }
        let original = match reply.finish() {
            crate::Finish::Calls(calls) => calls,
            _ => return Err(Error::Protocol("expected a complete tool proposal")),
        };
        let calls = original.as_slice();
        let proposals = calls
            .iter()
            .map(|call| ProposedCall {
                id: &call.id,
                name: &call.name,
            })
            .collect::<Vec<_>>();
        let proposed_event = self
            .machine
            .propose_batch(&proposals, true)
            .map_err(|error| match error {
                aw_agent_kernel::turn::Error::Exhausted => {
                    Error::Limit("tool-call budget exhausted; no calls from this round executed")
                }
                aw_agent_kernel::turn::Error::DuplicateCall => {
                    Error::Protocol("duplicate tool-call ID; no replay")
                }
                aw_agent_kernel::turn::Error::InvalidCall => {
                    Error::Protocol("incomplete or invalid tool proposal; no calls executed")
                }
                _ => Error::Protocol("portable tool batch admission rejected"),
            })?;
        let exhausted = self.family.as_ref().and_then(|family| {
            specialist::Family::group(family, agent.lineage.as_deref(), calls.len()).err()
        });
        self.portable_trace.push(proposed_event);
        // A mixed undeclared batch cannot expose any proposal to Tool
        // callbacks or Hooks. The original denial path receipts every ID.
        let all_declared = calls
            .iter()
            .all(|call| self.specs.iter().any(|spec| spec.name == call.name));
        let veto = exhausted.or_else(|| match current_round {
            Some((policy, entry)) if all_declared => {
                entry.check(policy, Proposal::Calls(original)).err()
            }
            _ => None,
        });
        let validate = if self.residence.is_some() && all_declared && veto.is_none() {
            calls
                .iter()
                .map(|call| {
                    if agent.tools.get(&call.name)?.tool.read_component().is_some() {
                        return None;
                    }
                    agent
                        .tools
                        .allows_bound(
                            &self.identity.actor,
                            &agent.tool_policy,
                            &call.name,
                            step_gate,
                        )
                        .then(|| call.clone())
                })
                .collect()
        } else {
            Vec::new()
        };
        let remaining = current_round.map(|(_, entry)| entry.remaining_calls);
        self.proposal = Some(Proposed {
            reply,
            assistant,
            invocation_context,
            all_declared,
            veto,
            remaining,
        });
        Ok(Step::Proposal { validate })
    }
}
