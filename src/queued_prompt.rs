//! Explicit foreground Inputs. Only an exact live control can affect this Turn.
//! Publishing a follow-up never drives the mailbox.
use super::{terminal, tui, Error, Host, PersistentSession, PromptSource, Result};
use aw::input_history::{Origin, Source};
use aw_store::{
    AgentInputAdd, AgentInputIntent, AgentInputMutationOperation, AgentInputMutationReceipt,
    AgentInputMutationState, HostOperationReceipt, PublishedFollowup, QueueState,
};

// Release only this acquisition if preflight, the switch, or admission
// fails. After atomic Run admission the exact fence can no longer match.
pub(super) struct DueRetry {
    store: aw_store::SessionStore,
    pub(super) claim: aw_store::RetryClaim,
    pub(super) source: Source,
}

impl Drop for DueRetry {
    fn drop(&mut self) {
        let actor = &self.claim.operation().identity.actor;
        let _ = self.store.abandon_retry_claim(actor, &self.claim);
    }
}

// Both native presenters execute through the same Actor and Queue permit.
// Always await settlement, even when the terminal requests cancellation.
pub(super) async fn drive_bound(
    owner: &aw::actor_owner::Service,
    agent: &mut aw::Agent,
    selected: &aw::ProviderSelection,
    text: &str,
    source: &PromptSource,
    cancel: aw::CancellationToken,
    event: impl FnMut(&aw::AgentEvent) -> Result<()> + Send,
) -> Result<aw_agent_core::Turn> {
    let permit = if let PromptSource::Queued(sent) = source {
        if agent.needs_reconciliation() || cancel.is_cancelled() {
            return Err(Error::Conflict(
                "delivery cancelled or pending inspection; Input preserved",
            ));
        }
        match owner.admit_followup(agent, selected, sent)? {
            aw_store::QueueAdmission::Claimed(permit) => Some(permit),
            aw_store::QueueAdmission::Idle => {
                return Err(Error::Conflict("not the next eligible queued Input"))
            }
            aw_store::QueueAdmission::Deferred(_) => {
                return Err(Error::Conflict(
                    "execution root or budget is busy; Input remains pending",
                ))
            }
            aw_store::QueueAdmission::StoreBusy(error) => return Err(error),
        }
    } else {
        owner.submit_bound_text_from(agent, text, source.attribution())?;
        None
    };

    let parent_cancel = aw::CancellationToken::new();
    let relay_signal = parent_cancel.clone();
    let relay = tokio::spawn(async move {
        tokio::select! {
            _ = crate::interrupt() => {},
            _ = cancel.cancelled() => {},
        }
        relay_signal.cancel();
    });
    let run = owner.run_once_selected_with_cancel(agent, selected, parent_cancel, event);
    let run = match permit {
        Some(permit) => permit.run(run).await,
        None => run.await,
    };
    relay.abort();
    run.and_then(|turn| {
        turn.ok_or(Error::Conflict(
            "accepted Agent Input produced no claimed Turn",
        ))
    })
}

fn keys(action: &str, key: &str) -> Result<(String, String)> {
    if key.is_empty()
        || key.len() > 48
        || !key
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || b"._-".contains(&ch))
    {
        return Err(Error::Config(
            "Use a short Input key (1–48 letters, digits, '.', '_' or '-').".into(),
        ));
    }
    Ok((
        format!("{action}:add:{key}"),
        format!("{action}:send:{key}"),
    ))
}

fn parse(args: &str) -> Result<(&str, &str)> {
    args.split_once(char::is_whitespace)
        .filter(|(_, text)| !text.trim().is_empty())
        .ok_or_else(|| Error::Config("Expected KEY TEXT".into()))
}

fn publication(
    saved: &PersistentSession,
    current: &str,
    action: &str,
    key: &str,
) -> Result<AgentInputMutationReceipt> {
    let (add, send) = keys(action, key)?;
    let receipt = |key: &str, operation| {
        let record = saved.store.host_operation_get(&saved.actor, current, key)?;
        match record {
            Some(HostOperationReceipt::Inputs(r))
                if r.agent_ref == current
                    && r.operation == operation
                    && r.state == AgentInputMutationState::Applied
                    && r.input_ids.len() == 1 => Ok(r),
            _ => Err(Error::Conflict(
                "no confirmed Input publication for this key; inspect /agent-inputs-list and /pending",
            )),
        }
    };
    let added = receipt(&add, AgentInputMutationOperation::Add)?;
    let sent = receipt(&send, AgentInputMutationOperation::Send)?;
    if added.input_ids != sent.input_ids {
        return Err(Error::Conflict("key identifies different Inputs"));
    }

    Ok(sent)
}

fn queued_prompt(saved: &PersistentSession, key: &str) -> Result<PublishedFollowup> {
    let current = saved.agent_snapshot()?.canonical_ref;
    let (_, send) = keys("queue", key)?;
    publication(saved, &current, "queue", key)?;
    saved
        .store
        .published_followup(&saved.actor, &current, &send)?
        .filter(|item| item.agent_ref() == current && item.after().is_none())
        .ok_or(Error::Conflict(
            "queued Input does not belong to this Agent",
        ))
}

fn control_intent(action: &str, turn: u64) -> Result<AgentInputIntent> {
    match action {
        "steer" => Ok(AgentInputIntent::Steer { turn }),
        "interrupt" => Ok(AgentInputIntent::Interrupt { turn }),
        _ => Err(Error::Config("Expected steer or interrupt".into())),
    }
}

fn control_status(saved: &PersistentSession, action: &str, key: &str, turn: u64) -> Result<String> {
    let current = saved.agent_snapshot()?.canonical_ref;
    let sent = publication(saved, &current, action, key)?;
    let fact = sent.control_fact(
        &saved.store,
        &saved.actor,
        saved.handle.session_id(),
        &control_intent(action, turn)?,
    )?;
    Ok(format!(
        "Turn {turn} · {action} {key} · {:?} · not a new Turn",
        fact.state
    ))
}

fn publish(
    saved: &PersistentSession,
    owner: &aw::actor_owner::Service,
    action: &str,
    key: &str,
    text: String,
    intent: AgentInputIntent,
) -> Result<bool> {
    let (add_key, send_key) = keys(action, key)?;
    let snapshot = saved.agent_snapshot()?;
    let current = snapshot.canonical_ref.as_str();
    let receiver = aw::actor_owner::ForegroundReceiver {
        canonical: current,
        owner,
    };
    let service = aw_host::Service::from_store(saved.store.clone());
    let inputs = service.inputs(&receiver);
    let context =
        aw_host::CallContext::from_trusted_host(&saved.actor, current, &snapshot.project_ref)?
            .with_agent_state_writer_epoch(owner.bound_peer_scope().4);
    // Replay the original Add fingerprint, not an Add against today's plan.
    // A lost response or another draft edit must not duplicate the Input.
    let prior = saved
        .store
        .host_operation_get(&saved.actor, current, &add_key)?;
    let revision = match &prior {
        None => inputs.plan(&context, current)?.revision,
        Some(HostOperationReceipt::Inputs(r))
            if r.operation == AgentInputMutationOperation::Add =>
        {
            r.resulting_revision
                .and_then(|n| n.checked_sub(1))
                .ok_or(Error::Conflict("unconfirmed staged Input"))?
        }
        _ => return Err(Error::Conflict("key belongs to another operation")),
    };
    let item = AgentInputAdd {
        text,
        intent,
        before: None,
        after: None,
    };
    let added = inputs.add_keyed(
        &context,
        &add_key,
        current,
        std::slice::from_ref(&item),
        revision,
    )?;
    let [id] = added.input_ids.as_slice() else {
        return Err(Error::Conflict("expected one staged Input"));
    };
    if saved
        .store
        .host_operation_get(&saved.actor, current, &send_key)?
        .is_none()
    {
        let revision = saved.store.host_inputs_pristine_revision(
            &saved.actor,
            current,
            current,
            id,
            &item.intent,
            &item.text,
        )?;
        inputs.send_keyed(
            &context,
            &send_key,
            current,
            Some(&added.input_ids),
            revision,
        )?;
    }

    Ok(prior.is_none())
}

fn enqueue(
    saved: &PersistentSession,
    owner: &aw::actor_owner::Service,
    key: &str,
    text: String,
    source: Source,
) -> Result<(PublishedFollowup, bool)> {
    let fresh = publish(
        saved,
        owner,
        "queue",
        key,
        text,
        AgentInputIntent::Followup { after: None },
    )?;
    let sent = queued_prompt(saved, key)?;
    let missing_source = fresh && owner.note_followup_source(&sent, source).is_err();
    Ok((sent, missing_source))
}

impl Host {
    pub(super) fn live_publisher(&self) -> Option<tui::live_input::Publisher> {
        let saved = self.persistent.clone()?;
        let turn = self.agent.as_ref()?.next_turn_id();
        let source = Source::new(Origin::Human);
        let owner = self
            .agent_jobs_owner
            .clone()?
            .with_control_source(source.clone());
        let project = self
            .project
            .as_ref()
            .map(|p| (p.root.clone(), p.approved_files.clone()));
        let config = self.resource_config_path.clone();
        let cwd = self.context.working_directory.clone();
        let resources = self.resources.clone();
        Some(std::sync::Arc::new(move |command, args| {
            let action = command.trim_start_matches('/');
            let (key, text) = parse(args)?;
            let current = project
                .as_ref()
                .map(|(root, approved)| {
                    Host::verified_project(root, &cwd, config.as_deref(), approved)
                })
                .transpose()?;
            if action == "queue" {
                let text = resources.render_prompt(current.as_ref(), text.to_owned())?;
                let (sent, missing_source) = enqueue(&saved, &owner, key, text, source.clone())?;
                let note = if missing_source {
                    " · source unknown"
                } else {
                    ""
                };
                Ok(format!(
                    "Queue {key} · {:?}{note} · /pending show {key}",
                    sent.queue().state
                ))
            } else {
                let intent = control_intent(action, turn)?;
                publish(&saved, &owner, action, key, text.to_owned(), intent)?;
                control_status(&saved, action, key, turn)
            }
        }))
    }

    fn prepare_due_retry(&mut self, turn: u64) -> Result<(String, PromptSource)> {
        let saved = self.stored()?;
        let agent = self
            .agent
            .as_ref()
            .ok_or(Error::Denied("open the original Agent first"))?;
        let last = agent
            .turns()
            .last()
            .filter(|t| t.id == turn)
            .ok_or(Error::Conflict(
                "retry requires the latest Turn on the original Agent",
            ))?;
        if agent.needs_reconciliation()
            || last.outcome != aw::conversation::Outcome::Failed
            || last.actor.as_ref() != Some(&saved.actor)
            || !last.tool_records.is_empty()
            || !last.answer.is_empty()
            || last.invocations.len() > 1
            || last.context_messages.len() > 1
        {
            return Err(Error::Denied(
                "retry requires an inspected, failed opening model step",
            ));
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_micros()).ok())
            .ok_or(Error::Storage("invalid retry clock"))?;
        let claim = saved
            .handle
            .claim_pending_retry(turn, "native-foreground", now)?
            .ok_or(Error::Conflict("no available due retry for this Turn"))?;
        let due = Box::new(DueRetry {
            store: saved.store.clone(),
            claim,
            source: self.last_prompt_source(),
        });
        let op = due.claim.operation();
        if last.prompt != op.prompt {
            return Err(Error::Conflict("original retry Input changed"));
        }
        self.fork_for_retry(op)?;
        Ok((op.prompt.clone(), PromptSource::DueRetry(due)))
    }

    pub(super) fn show_control(
        &self,
        action: &str,
        turn: u64,
        key: &str,
        feedback: &mut tui::feedback::Feedback,
    ) -> Result<()> {
        let status = control_status(self.stored()?, action, key, turn)?;
        feedback.line(format_args!("{status}"));
        Ok(())
    }

    pub(super) fn queue_prompt(
        &mut self,
        args: &str,
        source: Source,
        feedback: &mut tui::feedback::Feedback,
    ) -> Result<()> {
        let (key, text) = parse(args)?;
        self.stored()?;
        let text = self.prepare_prompt_text(text.to_owned(), &PromptSource::Input)?;
        self.ensure(false, "Saved Agent")?;
        let owner = self
            .agent_jobs_owner
            .as_ref()
            .ok_or(Error::Denied("queue requires a saved local Agent"))?;
        let (sent, missing_source) = enqueue(self.stored()?, owner, key, text, source)?;
        if missing_source {
            feedback.line(format_args!(
                "Live source unavailable; queue receipt retained."
            ));
        }
        show(key, &sent, feedback);
        Ok(())
    }

    pub(super) fn show_queued_prompt(
        &self,
        key: &str,
        feedback: &mut tui::feedback::Feedback,
    ) -> Result<()> {
        show(key, &queued_prompt(self.stored()?, key)?, feedback);
        Ok(())
    }

    pub(super) fn prepare_pending_prompt(&mut self, args: &str) -> Result<(String, PromptSource)> {
        let mut parts = args.split_whitespace();
        match parts.next() {
            Some("retry") => {
                let turn = parts
                    .next()
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|&t| t != 0 && parts.next().is_none())
                    .ok_or_else(|| Error::Config("/pending retry TURN".into()))?;
                return self.prepare_due_retry(turn);
            }
            Some("run") => {}
            _ => {
                return Err(Error::Config(
                    "/pending run KEY ID or /pending retry TURN".into(),
                ))
            }
        }
        let (Some(key), Some(id), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(Error::Config("/pending run KEY ID".into()));
        };
        let sent = queued_prompt(self.stored()?, key)?;
        let queue = sent.queue();
        if queue.state != QueueState::Pending || queue.revision != 1 || queue.request_id != id {
            return Err(Error::Conflict(
                "expected the original unedited pending Input; check /pending show KEY",
            ));
        }
        Ok((
            format!("Queued input · {key}"),
            PromptSource::Queued(Box::new(sent)),
        ))
    }
}

fn show(key: &str, sent: &PublishedFollowup, feedback: &mut tui::feedback::Feedback) {
    let item = sent.queue();
    feedback.line(format_args!(
        "Queue {key} · {:?} · {} rev {}",
        item.state,
        terminal::safe_text(&item.request_id),
        item.revision
    ));
    if let (Some(turn), Some((status, attachment))) = (item.turn_id, sent.execution()) {
        feedback.line(format_args!("Turn {turn} · {status:?} · {attachment:?}"));
    } else if item.state == QueueState::Pending && item.revision == 1 {
        feedback.line(format_args!(
            "Run once with the current model: /pending run {key} {}",
            item.request_id
        ));
    } else {
        feedback.line(format_args!(
            "No confirmed execution result for the original Input."
        ));
    }
}
