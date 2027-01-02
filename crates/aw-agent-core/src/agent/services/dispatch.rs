use super::*;

impl<F: FnMut(&AgentEvent) -> Result<()> + Send> Services<'_, F> {
    pub(super) async fn dispatch<C: Future<Output = ()> + Send>(
        &mut self,
        mut cursor: usize,
        mut cancel: Pin<&mut C>,
    ) -> Result<Step> {
        let agent = self.agent;
        let id = self.id;
        let step_gate = self.step_gate;
        let deadline = self.deadline;
        let Admitted {
            invocation_context,
            batch,
            revisions,
            fair_tool_output_bytes,
            expected,
        } = self.admitted.as_mut().ok_or(UNEXPECTED)?;
        if cursor != *expected
            || cursor >= batch.len()
            || self.machine.pending_call_id() != Some(&batch[cursor].0.id)
        {
            return Err(UNEXPECTED);
        }
        let first = cursor;
        let fair_tool_output_bytes = *fair_tool_output_bytes;
        let round = self.machine.rounds() - 1;
        // A steering/interrupt boundary may arrive while the previous
        // effect was running. Never drop that effect: only after its
        // factual receipt is journaled may the authenticated boundary
        // supersede the still-unstarted suffix of this provider batch.
        if cursor > 0 {
            if let Some(gate) = step_gate {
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
                            "same-Turn authority-update segment changed before suffix denial",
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
                        .push(portable_step(self.machine.reject_remaining())?);
                    let reason = match update.segment.boundary {
                        crate::AuthorityBoundaryKind::Steer => "steer",
                        crate::AuthorityBoundaryKind::Interrupt => "interrupt",
                        crate::AuthorityBoundaryKind::Input => {
                            return Err(Error::Protocol(
                                "Input segment cannot supersede an active tool suffix",
                            ))
                        }
                    };
                    for (call, _, spec, _) in &batch[cursor..] {
                        let output = ToolOutput::error(format!(
                        "ERROR: denied before execution (superseded by authenticated same-Turn {reason})"
                    ));
                        let record = ToolRecord {
                            authored: None,
                            call: call.clone(),
                            effect: spec.effect.clone(),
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
                    agent.batch_finished(id, round + 1, batch.len());
                    self.admitted = None;
                    return Ok(Step::Superseded);
                }
            }
        }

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
        // Model parallel:true must be explicit on each safe read.
        // A sequential model choice becomes a wave barrier, but
        // retains its actual Read effect for journal/reconciliation.
        let resident = self.residence.is_some();
        let effects = batch[cursor..].iter().map(|(call, tool, spec, dispatch)| {
            if (matches!(dispatch, tool::NativeDispatch::Component(_))
                || (matches!(dispatch, tool::NativeDispatch::Ordinary)
                    && (!resident || tool.worker_wave())))
                && spec.effect == ToolEffect::Read
                && call.arguments.get("parallel").and_then(|v| v.as_bool()) == Some(true)
            {
                PortableEffect::Read
            } else {
                PortableEffect::Unknown
            }
        });
        let read_size = aw_agent_kernel::turn::read_wave_len_iter(
            effects,
            agent.tool_policy.max_parallel_reads,
        );
        // Only an explicitly granted trusted Bash and the user's
        // opt-in can honor the model's parallel=true preference.
        // Adjacent commands marked false/omitted are barriers.
        let bash_size = if agent.tool_policy.allow_parallel_bash {
            let pending = &batch[cursor..];
            let mut count = 0usize;
            for (call, tool, spec, dispatch) in
                pending.iter().take(agent.tool_policy.max_parallel_bash)
            {
                let candidate = matches!(dispatch, tool::NativeDispatch::Ordinary)
                    && (!resident || tool.worker_wave())
                    && spec.effect == ToolEffect::Process
                    && matches!(call.name.as_str(), "bash" | "pwsh" | "powershell")
                    && call.arguments.get("parallel").and_then(|v| v.as_bool()) == Some(true)
                    && agent
                        .tools
                        .source_of(&call.name)
                        .is_some_and(|source| *source == ToolSource::trusted_host());
                if !candidate
                    || pending[..count].iter().any(|(earlier, _, _, _)| {
                        earlier.name != call.name
                            || !crate::tool::guarded_parallel_hint(
                                tool.as_ref(),
                                &earlier.arguments,
                                &call.arguments,
                            )
                    })
                {
                    break;
                }
                count += 1;
            }
            count
        } else {
            0
        };
        let wave = if read_size >= 2 {
            Some((WaveKind::Read, read_size))
        } else if bash_size >= 2 {
            Some((WaveKind::Bash, bash_size))
        } else {
            None
        };
        if let Some((wave_kind, wave_size)) = wave {
            self.portable_trace.push(portable_step(
                self.machine.begin_wave(wave_kind, wave_size),
            )?);
            let wave_start = self.turn.tool_records.len();
            let wave = &batch[cursor..cursor + wave_size];

            // Durable per-tool intent records are appended strictly
            // in model proposal order before any wave effect starts.
            // If admission fails, close only acknowledged intents:
            // an append rejected by storage is not known committed.
            let mut acknowledged = 0;
            let launch = async {
                for (call, _, spec, _) in wave {
                    self.selection_reader.revalidate()?;
                    let index = self.turn.tool_records.len();
                    let record = ToolRecord {
                        authored: None,
                        call: call.clone(),
                        effect: spec.effect.clone(),
                        execution_site: agent.tool_policy.execution_site.clone(),
                        status: ToolStatus::Running,
                        output: None,
                    };
                    self.portable_trace.push(portable_step(
                        self.machine
                            .prepare_wave_intent(&call.id, portable_effect(&spec.effect)),
                    )?);
                    if let Some(j) = &agent.journal {
                        controlled(
                            j.append(
                                id,
                                JournalEntry::ToolStarted {
                                    record: record.clone(),
                                    source: Some(crate::ToolSourceEvidence::from_source(
                                        agent.tools.source_of(&call.name).ok_or(Error::Denied(
                                            "Tool source missing before immutable intent",
                                        ))?,
                                    )),
                                },
                            ),
                            cancel.as_mut(),
                            deadline,
                        )
                        .await?;
                    }
                    self.turn.tool_records.push(record);
                    acknowledged += 1;
                    self.portable_trace
                        .push(portable_step(self.machine.wave_intent_recorded())?);
                    notify(
                        &self.sender,
                        &mut self.on_event,
                        AgentEvent::ToolStarted {
                            turn_id: id,
                            record: self.turn.tool_records[index].clone(),
                        },
                    )?;
                }
                // Both the source lease and exact current registry
                // grants are checked after all intents were flushed.
                access.check(&mut self.selection_reader).await?;
                for (call, _, spec, _) in wave {
                    if let Some((original, source, effect)) = revisions.get(&call.id) {
                        agent.revalidate_tool_revision(
                            RevisionEvidence {
                                original,
                                revised: call,
                                spec,
                                source,
                                effect,
                            },
                            &self.identity,
                            step_gate,
                        )?;
                    }
                }
                let authorized = wave.iter().all(|(call, _, _, _)| {
                    agent.tools.allows_bound(
                        &self.identity.actor,
                        &agent.tool_policy,
                        &call.name,
                        step_gate,
                    )
                });
                portable_step(self.machine.start_wave(authorized))
            }
            .await;
            match launch {
                Ok(event) => self.portable_trace.push(event),
                Err(error) => {
                    let closed = close_interrupted_reads(
                        agent.journal.as_ref(),
                        &mut self.turn,
                        wave_start,
                        acknowledged,
                    )
                    .await?;
                    for record in closed {
                        let _ = notify(
                            &self.sender,
                            &mut self.on_event,
                            AgentEvent::ToolFinished {
                                turn_id: id,
                                record,
                            },
                        );
                    }
                    return Err(error);
                }
            }

            let lane = self.residence.as_deref_mut().map(resident::Wave::new);
            let jobs = FuturesUnordered::new();
            for (ordinal, (call, tool, spec, dispatch)) in wave.iter().enumerate() {
                let lane = lane.as_ref();
                let result_ceiling = agent
                    .tools
                    .result_ceiling_of(&call.name)
                    .ok_or(Error::Denied("tool result ceiling missing at dispatch"))?;
                let result_budget = per_tool_result_budget(fair_tool_output_bytes, result_ceiling)?;
                let token = CancellationToken::new();
                let guard = CancelOnDrop(token.clone());
                let access = &access;
                let registry = &agent.tools;
                let policy = &agent.tool_policy;
                let member = access.identity;
                let selection = &self.active_selection;
                let scope = invocation_context.scope.clone();
                let execution_owner = agent.execution_binding.clone();
                let execution_scope = agent.execution_scope.clone();
                let revision =
                    revisions
                        .get(&call.id)
                        .map(|(original, source, effect)| RevisionEvidence {
                            original,
                            revised: call,
                            spec,
                            source,
                            effect,
                        });
                jobs.push(async move {
                    // Each callback owns its lifetime, not the whole wave.
                    let _guard = guard;
                    let mut tool_reader = selection.reader()?;
                    // No async task may rely just on the gate above:
                    // each tool rechecks actor, site and source at
                    // its actual dispatch, after journal flush.
                    access.check(&mut tool_reader).await?;
                    access.check_tool(&call.name, revision)?;
                    let context = ToolContext {
                        actor: member.actor.clone(),
                        turn_id: id,
                        call_id: call.id.clone(),
                        source: registry
                            .source_of(&call.name)
                            .ok_or(Error::Denied("tool source missing at dispatch"))?
                            .clone(),
                        effect: registry
                            .effect_of(&call.name)
                            .ok_or(Error::Denied("tool effect missing at dispatch"))?
                            .clone(),
                        execution_site: policy.execution_site.clone(),
                        cancellation: token,
                        result_budget_bytes: result_budget,
                        identity: member.clone(),
                        scope,
                        execution_owner,
                        resource_domain: agent.resource_domain().cloned(),
                        execution_scope,
                        live_step_gate: step_gate.map(|gate| gate.shared_gate()).transpose()?,
                    };
                    let output = crate::cancellation::timeout_at(
                        deadline.min(Instant::now() + policy.timeout),
                        async {
                            if let tool::NativeDispatch::Component(component) = dispatch {
                                component.execute(context, &call.arguments).await
                            } else if let Some(lane) = lane {
                                lane.execute(&agent.binding_authority, tool.as_ref(), context, call)
                                    .await
                            } else {
                                tool.execute(context, &call.arguments).await
                            }
                        },
                    )
                    .await
                    .map_err(|_| Error::Timeout)??;
                    output.validate_with_limit(result_ceiling)?;
                    Ok::<_, Error>((ordinal, output.bounded(result_budget)?))
                });
            }
            // FuturesUnordered polls concurrently without detached
            // workers. On failure, timeout or cancellation, dropping
            // this controlled future cancels all remaining reads.
            let wave_output = controlled(
                async move {
                    let mut ready = vec![None::<ToolOutput>; wave_size];
                    let mut jobs = jobs;
                    while let Some(result) = jobs.next().await {
                        let (ordinal, output) = result?;
                        ready[ordinal] = Some(output);
                    }
                    Ok(ready)
                },
                cancel.as_mut(),
                deadline,
            )
            .await;
            let wave_output = match wave_output {
                Ok(outputs) => {
                    // Revocation during an in-flight read cannot
                    // leak stale content into the next model round.
                    let check = async {
                        access.check(&mut self.selection_reader).await?;
                        for (call, _, spec, _) in wave {
                            if let Some((original, source, effect)) = revisions.get(&call.id) {
                                agent.revalidate_tool_revision(
                                    RevisionEvidence {
                                        original,
                                        revised: call,
                                        spec,
                                        source,
                                        effect,
                                    },
                                    &self.identity,
                                    step_gate,
                                )?;
                            }
                        }
                        if wave.iter().any(|(call, _, _, _)| {
                            !agent.tools.allows_bound(
                                &self.identity.actor,
                                &agent.tool_policy,
                                &call.name,
                                step_gate,
                            )
                        }) {
                            return Err(Error::Denied("read wave source revoked during execution"));
                        }
                        Ok::<(), Error>(())
                    }
                    .await;
                    check.map(|()| outputs)
                }
                failed => failed,
            };
            let outputs = match wave_output {
                Ok(outputs) => outputs,
                Err(error) => {
                    // An entire failed wave is interrupted, with
                    // every acknowledged intent closed in order.
                    // The model sees NONE of its partial results.
                    let closed = close_interrupted_reads(
                        agent.journal.as_ref(),
                        &mut self.turn,
                        wave_start,
                        wave_size,
                    )
                    .await?;
                    for record in closed {
                        let _ = notify(
                            &self.sender,
                            &mut self.on_event,
                            AgentEvent::ToolFinished {
                                turn_id: id,
                                record,
                            },
                        );
                    }
                    if cursor + wave_size == batch.len() {
                        agent.batch_finished(id, round + 1, batch.len());
                    }
                    return Err(error);
                }
            };
            self.portable_trace
                .push(portable_step(self.machine.settle_wave())?);
            // First seal every factual effect result in the durable
            // journal in original order. A later hook veto or grant
            // revocation cannot erase receipts for completed reads.
            for (ordinal, output) in outputs.iter().enumerate() {
                let output = output
                    .as_ref()
                    .ok_or(Error::Protocol("missing completed read wave result"))?;
                let index = wave_start + ordinal;
                self.turn.tool_records[index].status = if output.is_error {
                    ToolStatus::Failed
                } else {
                    ToolStatus::Succeeded
                };
                self.turn.tool_records[index].output = Some(output.clone());
                if let Some(exchange) = self
                    .exchange
                    .as_mut()
                    .filter(|_| cursor + ordinal + 1 == batch.len())
                {
                    exchange
                        .complete(
                            exchange::ReadCut {
                                agent,
                                prefix: &self.turn,
                                messages: &self.messages,
                                segment: self.journaled_authority_segment.as_ref(),
                                declarations: self.tool_declarations,
                                answer_limit: self.answer_limit,
                            },
                            wave_start,
                        )
                        .await?;
                } else if let Some(j) = &agent.journal {
                    controlled(
                        j.append(
                            id,
                            JournalEntry::ToolFinished {
                                record: self.turn.tool_records[index].clone(),
                            },
                        ),
                        cancel.as_mut(),
                        deadline,
                    )
                    .await?;
                }
                self.portable_trace
                    .push(portable_step(self.machine.wave_receipt_recorded())?);
            }
            if cursor + wave_size == batch.len() {
                agent.batch_finished(id, round + 1, batch.len());
            }
            // Only after all receipts are persisted may ordered
            // post-tool hooks and model-visible outputs be exposed.
            // Revocation by a hook or connection invalidation blocks
            // publication, but never deletes truthful past receipts.
            for (ordinal, output) in outputs.into_iter().enumerate() {
                let output = output.ok_or(Error::Protocol("missing completed read wave result"))?;
                let (call, _, spec, _) = &wave[ordinal];
                let result_ceiling =
                    agent
                        .tools
                        .result_ceiling_of(&call.name)
                        .ok_or(Error::Denied(
                            "tool result ceiling missing before publication",
                        ))?;
                let result_budget = per_tool_result_budget(fair_tool_output_bytes, result_ceiling)?;
                let revision =
                    revisions
                        .get(&call.id)
                        .map(|(original, source, effect)| RevisionEvidence {
                            original,
                            revised: call,
                            spec,
                            source,
                            effect,
                        });
                if let Some(revision) = revision {
                    agent.revalidate_tool_revision(revision, &self.identity, step_gate)?;
                }
                let index = wave_start + ordinal;
                let _ = notify(
                    &self.sender,
                    &mut self.on_event,
                    AgentEvent::ToolFinished {
                        turn_id: id,
                        record: self.turn.tool_records[index].clone(),
                    },
                );
                let public = controlled(
                    access.project_result(
                        &mut self.selection_reader,
                        &self.specs,
                        call,
                        output,
                        revision,
                        result_budget,
                    ),
                    cancel.as_mut(),
                    deadline,
                )
                .await?;
                let message = tool_result_message(
                    id * 1024 + self.turn.context_messages.len() as u64,
                    call,
                    &public,
                );
                self.turn.context_messages.push(message.clone());
                self.messages.push(message);
            }
            cursor += wave_size;
        } else {
            // Barrier or singleton path preserves the original
            // exact journal/tool events and portable E2 trace.
            let (call, tool, spec, dispatch) = batch[cursor].clone();
            let result_ceiling = agent
                .tools
                .result_ceiling_of(&call.name)
                .ok_or(Error::Denied("tool result ceiling missing at dispatch"))?;
            let result_budget = per_tool_result_budget(fair_tool_output_bytes, result_ceiling)?;
            cursor += 1;
            self.selection_reader.revalidate()?; // account revocation also stops further paid/tool work
            let index = self.turn.tool_records.len();
            let record = ToolRecord {
                authored: None,
                call: call.clone(),
                effect: spec.effect.clone(),
                execution_site: agent.tool_policy.execution_site.clone(),
                status: ToolStatus::Running,
                output: None,
            };
            let revision =
                revisions
                    .get(&call.id)
                    .map(|(original, source, effect)| RevisionEvidence {
                        original,
                        revised: &call,
                        spec,
                        source,
                        effect,
                    });
            let reviewed = if let tool::NativeDispatch::Reviewed(approval) = dispatch {
                let grant = controlled(
                    access.approve_native_call(
                        approval,
                        &mut self.selection_reader,
                        invocation_context,
                        (&call, first),
                        revision,
                        result_budget,
                    ),
                    cancel.as_mut(),
                    deadline,
                )
                .await?;
                Some((approval, grant))
            } else {
                None
            };
            // Tool intent cannot be executed or skipped out of order.
            self.portable_trace.push(portable_step(
                self.machine
                    .prepare_tool(&call.id, portable_effect(&spec.effect)),
            )?);
            if let Some(j) = &agent.journal {
                j.append(
                    id,
                    JournalEntry::ToolStarted {
                        record: record.clone(),
                        source: Some(crate::ToolSourceEvidence::from_source(
                            agent.tools.source_of(&call.name).ok_or(Error::Denied(
                                "Tool source missing before immutable intent",
                            ))?,
                        )),
                    },
                )
                .await?;
            }
            // An unacknowledged intent is not a factual Tool record.
            // An ambiguous journal failure still fences recovery:
            // the immutable journal and final projection must agree.
            self.turn.tool_records.push(record);
            self.portable_trace
                .push(portable_step(self.machine.intent_recorded())?);
            notify(
                &self.sender,
                &mut self.on_event,
                AgentEvent::ToolStarted {
                    turn_id: id,
                    record: self.turn.tool_records[index].clone(),
                },
            )?;
            let token = CancellationToken::new();
            let guard = CancelOnDrop(token.clone());
            let tool_deadline = deadline.min(Instant::now() + agent.tool_policy.timeout);
            let mut result_budget = result_budget;
            let entry = async |reader: &mut SelectionReader| {
                // An acknowledged intent is not a grant to enter Tool code.
                access.check(reader).await?;
                access.check_tool(&call.name, revision)?;
                if let Some((_, grant)) = &reviewed {
                    agent
                        .binding_authority
                        .revalidate(&self.identity.actor, grant.binding())?;
                }
                self.portable_trace
                    .push(portable_step(self.machine.start_effect(true))?);
                Ok::<ToolContext, Error>(ToolContext {
                    actor: self.identity.actor.clone(),
                    turn_id: id,
                    call_id: call.id.clone(),
                    source: agent
                        .tools
                        .source_of(&call.name)
                        .ok_or(Error::Denied("tool source missing at dispatch"))?
                        .clone(),
                    effect: agent
                        .tools
                        .effect_of(&call.name)
                        .ok_or(Error::Denied("tool effect missing at dispatch"))?
                        .clone(),
                    execution_site: agent.tool_policy.execution_site.clone(),
                    cancellation: token,
                    result_budget_bytes: result_budget,
                    identity: self.identity.clone(),
                    scope: invocation_context.scope.clone(),
                    execution_owner: agent.execution_binding.clone(),
                    resource_domain: agent.resource_domain().cloned(),
                    execution_scope: agent.execution_scope.clone(),
                    live_step_gate: step_gate.map(|gate| gate.shared_gate()).transpose()?,
                })
            };
            let output = if let tool::NativeDispatch::Authored(scope) = &dispatch {
                match controlled(
                    entry(&mut self.selection_reader),
                    cancel.as_mut(),
                    tool_deadline,
                )
                .await
                {
                    Ok(context) => {
                        let mut read = NativeReadPort::new(
                            &access,
                            scope,
                            &call,
                            context.clone(),
                            &mut self.selection_reader,
                            &mut self.machine,
                            &mut self.portable_trace,
                            &mut self.turn.tool_records,
                            &self.sender,
                            &mut self.on_event,
                            tool_deadline,
                            result_budget,
                        )?;
                        let output = controlled(
                            async {
                                if let Some(worker) = &mut self.residence {
                                    worker
                                        .execute(
                                            &agent.binding_authority,
                                            tool.as_ref(),
                                            context,
                                            &call,
                                            resident::Dispatch::Authored(&mut read),
                                        )
                                        .await
                                } else {
                                    tool.execute_with_read(context, &call.arguments, &mut read)
                                        .await
                                }
                            },
                            cancel.as_mut(),
                            tool_deadline,
                        )
                        .await;
                        // Callback authority ends before draining a durable child receipt.
                        guard.0.cancel();
                        let (output, budget) = read.finish(output).await?;
                        result_budget = budget;
                        output
                    }
                    Err(error) => Err(error),
                }
            } else {
                controlled(
                    async {
                        let context = entry(&mut self.selection_reader).await?;
                        #[cfg(feature = "realtime")]
                        if let tool::NativeDispatch::Guide(mark) = &dispatch {
                            return self
                                .options
                                .generation::<crate::realtime::Timeline>()?
                                .ok_or(UNEXPECTED)?
                                .publish_mark(&self.active_selection, context, **mark);
                        }
                        if let tool::NativeDispatch::Component(component) = &dispatch {
                            return component.execute(context, &call.arguments).await;
                        }
                        if let tool::NativeDispatch::Specialist(plan) = &dispatch {
                            let family = self.family.as_ref().ok_or(UNEXPECTED)?;
                            if let Some(worker) = &mut self.residence {
                                let child = plan.invoke(agent, context.clone(), family);
                                return worker
                                    .execute(
                                        &agent.binding_authority,
                                        tool.as_ref(),
                                        context,
                                        &call,
                                        resident::Dispatch::Specialist(child),
                                    )
                                    .await;
                            }
                            return plan.invoke(agent, context, family).await;
                        }
                        let write = reviewed.is_some()
                            || (context.effect == ToolEffect::Write
                                && agent
                                    .frozen_harness
                                    .as_ref()
                                    .is_none_or(|h| h.toolset.is_some())
                                && agent.journal.is_some()
                                && context.source.is_trusted_host()
                                && agent.tools.claim_route_of(&call.name).is_none());
                        if write {
                            let port = NativeToolCall {
                                context,
                                access: &access,
                                reader: &mut self.selection_reader,
                                call: &call,
                                revision,
                                deadline: tool_deadline,
                                approved: reviewed
                                    .as_ref()
                                    .map(|(_, grant)| (tool.as_ref(), grant)),
                            };
                            if let Some(worker) = &mut self.residence {
                                worker
                                    .execute(
                                        &agent.binding_authority,
                                        tool.as_ref(),
                                        port.context().clone(),
                                        &call,
                                        resident::Dispatch::Write(Box::new(port)),
                                    )
                                    .await
                            } else if let Some((approval, _)) = &reviewed {
                                approval.execute_approved(port, &call.arguments).await
                            } else {
                                tool.execute_write(port, &call.arguments).await
                            }
                        } else if let Some(worker) = &mut self.residence {
                            worker
                                .execute(
                                    &agent.binding_authority,
                                    tool.as_ref(),
                                    context,
                                    &call,
                                    resident::Dispatch::Ordinary,
                                )
                                .await
                        } else {
                            tool.execute(context, &call.arguments).await
                        }
                    },
                    cancel.as_mut(),
                    tool_deadline,
                )
                .await
            };
            drop(guard);
            match output {
                Ok(output) => {
                    output.validate_with_limit(result_ceiling)?;
                    let output = output.bounded(result_budget)?;
                    self.portable_trace
                        .push(portable_step(self.machine.settle_effect())?);
                    self.turn.tool_records[index].status = if output.is_error {
                        ToolStatus::Failed
                    } else {
                        ToolStatus::Succeeded
                    };
                    self.turn.tool_records[index].output = Some(output.clone());
                    if let Some(exchange) = self.exchange.as_mut().filter(|_| cursor == batch.len())
                    {
                        exchange
                            .complete(
                                exchange::ReadCut {
                                    agent,
                                    prefix: &self.turn,
                                    messages: &self.messages,
                                    segment: self.journaled_authority_segment.as_ref(),
                                    declarations: self.tool_declarations,
                                    answer_limit: self.answer_limit,
                                },
                                index,
                            )
                            .await?;
                    } else if let Some(j) = &agent.journal {
                        j.append(
                            id,
                            JournalEntry::ToolFinished {
                                record: self.turn.tool_records[index].clone(),
                            },
                        )
                        .await?;
                    }
                    self.portable_trace
                        .push(portable_step(self.machine.receipt_recorded())?);
                    let _ = notify(
                        &self.sender,
                        &mut self.on_event,
                        AgentEvent::ToolFinished {
                            turn_id: id,
                            record: self.turn.tool_records[index].clone(),
                        },
                    );
                    if cursor == batch.len() {
                        agent.batch_finished(id, round + 1, batch.len());
                    }
                    if matches!(dispatch, tool::NativeDispatch::Specialist(_)) {
                        if let Some(handlers) = agent.lifecycle().filter(|r| r.accepts_children()) {
                            controlled(
                                access.check(&mut self.selection_reader),
                                cancel.as_mut(),
                                deadline,
                            )
                            .await?;
                            access.check_tool(&call.name, revision)?;
                            handlers.accept_child(
                                HookContext::new(id, &self.identity),
                                &output.content,
                            )?;
                        }
                    }
                    let public = controlled(
                        access.project_result(
                            &mut self.selection_reader,
                            &self.specs,
                            &call,
                            output,
                            revision,
                            result_budget,
                        ),
                        cancel.as_mut(),
                        deadline,
                    )
                    .await?;
                    let message = tool_result_message(
                        id * 1024 + self.turn.context_messages.len() as u64,
                        &call,
                        &public,
                    );
                    self.turn.context_messages.push(message.clone());
                    self.messages.push(message);
                }
                Err(e) => {
                    self.turn.tool_records[index].status = ToolStatus::Interrupted;
                    if let Some(j) = &agent.journal {
                        j.append(
                            id,
                            JournalEntry::ToolFinished {
                                record: self.turn.tool_records[index].clone(),
                            },
                        )
                        .await?;
                    }
                    let _ = notify(
                        &self.sender,
                        &mut self.on_event,
                        AgentEvent::ToolFinished {
                            turn_id: id,
                            record: self.turn.tool_records[index].clone(),
                        },
                    );
                    if cursor == batch.len() {
                        agent.batch_finished(id, round + 1, batch.len());
                    }
                    return Err(e);
                }
            }
        }
        *expected = cursor;
        let receipt = Step::Receipted {
            width: cursor - first,
        };
        if cursor < batch.len() {
            return Ok(receipt);
        }
        self.admitted = None;
        if self
            .turn
            .context_messages
            .iter()
            .map(Message::context_bytes)
            .sum::<usize>()
            > tool::MAX_TRACE_BYTES
        {
            return Err(Error::Limit("tool trace budget reached"));
        }
        if !self.turn.answer.is_empty() {
            if self.turn.answer.len() + 2 > self.answer_limit {
                return Err(Error::Limit("response text limit reached"));
            }
            self.turn.answer.push_str("\n\n");
            if self.emit_deltas {
                notify(
                    &self.sender,
                    &mut self.on_event,
                    AgentEvent::Delta {
                        turn_id: id,
                        text: "\n\n".into(),
                    },
                )?;
            }
        }
        Ok(receipt)
    }
}
