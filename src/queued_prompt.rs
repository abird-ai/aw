//! Explicit foreground Inputs. Only an exact live control can affect this Turn.
//! Publishing a follow-up never drives the mailbox.
pub(super) mod recovery;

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
) -> Result<aw_agent_core::TurnRecord> {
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

fn retry_clock() -> Result<i64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_micros()).ok())
        .ok_or(Error::Storage("invalid retry clock"))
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
            Some(HostOperationReceipt::Inputs(r))
                if r.agent_ref == current
                    && r.operation == operation
                    && operation == AgentInputMutationOperation::Send
                    && matches!(action, "steer" | "interrupt") =>
            {
                Err(Error::Conflict(match r.state {
                    AgentInputMutationState::Rejected => {
                        "control Send rejected; check the staged Input in /agent-inputs-list"
                    }
                    _ => "control publication uncertain; inspect the original Input, do not resend",
                }))
            }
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

fn control_status(
    saved: &PersistentSession,
    action: &str,
    key: &str,
    turn: u64,
    inspect: bool,
) -> Result<String> {
    let (add, send) = keys(action, key)?;
    let fact = saved.handle.control_delivery(&add, &send, &control_intent(action, turn)?).or_else(|error| {
        // Preserve the original diagnostic for a rejected or uncertain Send.
        publication(saved, &saved.agent_snapshot()?.canonical_ref, action, key)?;
        Err(error)
    })?;
    let mut status = format!(
        "Turn {turn} · {action} {key} · {:?} · not a new Turn",
        fact.state
    );
    use aw_store::{AuthoritySteerState, TurnAttachment, TurnStatus};
    if !inspect {
        status.push_str(&format!(" · check /pending {action} {turn} {key}"));
        return Ok(status);
    }
    let Some(progress) = fact.progress else {
        status.push_str(" · original Turn unavailable; do not resend");
        return Ok(status);
    };
    let result = progress.status;
    status.push_str(&format!(" · {result:?}{}", answer_status(result)));
    if progress.provider_dispatch_unknown {
        status.push_str(" · provider dispatch unknown");
    }
    if let Some(kind) = progress.boundary {
        status.push_str(&format!(
            " · {kind:?} boundary recorded · model: admitted {}, started {}, responses {}",
            progress.model_admissions, progress.model_starts, progress.responses
        ));
        if progress.not_dispatched != 0 {
            status.push_str(&format!(", {} not dispatched", progress.not_dispatched));
        }
        status.push_str(if progress.responses == 0 {
            " · no confirmed response at this boundary; do not resend"
        } else {
            " · a response does not prove the update was answered; check /history"
        });
    } else if fact.state == AuthoritySteerState::Accepted && result == TurnStatus::Running {
        status.push_str(" · application not confirmed yet; wait for settlement");
    } else if fact.state == AuthoritySteerState::Accepted
        && matches!(result, TurnStatus::Completed | TurnStatus::Failed)
        && progress.attachment == TurnAttachment::Attached
        && !progress.provider_dispatch_unknown
    {
        status.push_str(&format!(
            " · application unconfirmed; do not resend · /pending recover {action} {turn} {key} checks for a proven unused update and copies it to an unsent draft"
        ));
    } else {
        status.push_str(" · inspect the original receipt; do not resend");
    }
    Ok(status)
}

fn publish(
    saved: &PersistentSession,
    owner: &aw::actor_owner::Service,
    action: &str,
    key: &str,
    text: String,
    intent: AgentInputIntent,
    source: Source,
) -> Result<()> {
    let (add_key, send_key) = keys(action, key)?;
    let snapshot = saved.agent_snapshot()?;
    let current = snapshot.canonical_ref.as_str();
    let service = aw_host::Service::from_store(saved.store.clone());
    let inputs = service.drafts();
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
    let (added, disposition) = inputs.add_keyed_with_disposition(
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
        let receiver =
            aw::actor_owner::ForegroundReceiver::new(current, owner, disposition, source);
        receiver.inputs(&service).send_keyed(
            &context,
            &send_key,
            current,
            Some(&added.input_ids),
            revision,
        )?;
    }

    Ok(())
}

fn enqueue(
    saved: &PersistentSession,
    owner: &aw::actor_owner::Service,
    key: &str,
    text: String,
    source: Source,
) -> Result<PublishedFollowup> {
    publish(
        saved,
        owner,
        "queue",
        key,
        text,
        AgentInputIntent::Followup { after: None },
        source,
    )?;
    queued_prompt(saved, key)
}

impl Host {
    // The standalone presenter has yielded the composer. Keep vault and
    // SQLite work off its thread, just as Workspace does on its owner.
    pub(super) fn terminal_input<T: Send>(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<T> + Send,
    ) -> Result<T> {
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .name("aw-terminal-input".into())
                .spawn_scoped(scope, move || work(self))?
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        })
    }

    pub(super) fn live_publisher(&self) -> Option<tui::live_input::Publisher> {
        let saved = self.persistent.clone()?;
        let turn = self.agent.as_ref()?.next_turn_id();
        let source = Source::new(Origin::Human);
        let owner = self.agent_jobs_owner.clone()?;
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
                let sent = enqueue(&saved, &owner, key, text, source.clone())?;
                Ok(format!(
                    "Queue {key} · {:?} · /pending show {key} · {} rev {}",
                    sent.queue().state,
                    terminal::safe_text(&sent.queue().request_id),
                    sent.queue().revision
                ))
            } else {
                let intent = control_intent(action, turn)?;
                publish(
                    &saved,
                    &owner,
                    action,
                    key,
                    text.to_owned(),
                    intent,
                    source.clone(),
                )?;
                control_status(&saved, action, key, turn, false)
            }
        }))
    }

    /// Called only by the explicitly armed, exact standalone owner. An
    /// ordinary open does not even inspect a prompt for automatic execution.
    pub(super) fn startup_retry_check(
        &mut self,
        mode: super::RecoveryCheck,
    ) -> Result<Option<(u64, i64)>> {
        let saved = self.stored()?;
        let Some(wait) = saved
            .retry_handle(&self.file_config)?
            .pending_head_retry()?
        else {
            return Ok(None);
        };
        if wait.policy_blocked || wait.is_expired() || wait.unknown_attempts != 0 {
            return Err(Error::Denied("startup retry is held; inspect /pending"));
        }
        let at = match mode {
            super::RecoveryCheck::Now if wait.due_at > retry_clock()? => return Ok(None),
            super::RecoveryCheck::Now => wait.due_at,
            super::RecoveryCheck::Wait => {
                self.ensure_retry_agent()?;
                let last = self.retry_candidate(wait.turn, true)?;
                let proof = self.startup_projection(last)?;
                let handle = self.stored()?.retry_handle(&self.file_config)?;
                if last.tool_records.is_empty() {
                    handle.startup_retry_at(wait.turn, proof)?
                } else {
                    handle.tool_retry_at(wait.turn, proof)?
                }
            }
        };
        Ok(Some((wait.turn, at)))
    }

    fn ensure_retry_agent(&mut self) -> Result<()> {
        // A resumed terminal may have only a saved handle. Never create a
        // Session here or require a separate /history to load the original.
        self.stored()?;
        self.ensure(false, "Resumed session")
    }

    fn retry_candidate(&self, turn: u64, startup: bool) -> Result<&aw::conversation::Turn> {
        let saved = self.stored()?;
        let agent = self.agent.as_ref().ok_or(Error::Storage("agent missing"))?;
        let last = agent
            .turns()
            .last()
            .filter(|t| t.id == turn)
            .ok_or(Error::Conflict(
                "retry requires the latest Turn on the original Agent",
            ))?;
        // Only the named, explicitly Tool-scoped recovery command can enter
        // this lane. The Agent and Store independently check the exact round.
        if startup
            && matches!(
                self.tools.mode,
                aw::ToolMode::ReadOnly | aw::ToolMode::Workspace
            )
            && last.actor.as_ref() == Some(&saved.actor)
            && !last.tool_records.is_empty()
        {
            return Ok(last);
        }
        if agent.needs_reconciliation()
            || last.outcome != aw::conversation::Outcome::Failed
            || last.actor.as_ref() != Some(&saved.actor)
            || !last.tool_records.is_empty()
            || !last.answer.is_empty()
            || (last.invocations.len() > 1
                && last
                    .invocations
                    .iter()
                    .any(|i| i.outcome != "not_dispatched"))
            || last.context_messages.len() > 1
        {
            return Err(Error::Denied(
                "retry requires an inspected, failed opening model step",
            ));
        }
        Ok(last)
    }

    fn startup_projection(&self, last: &aw::conversation::Turn) -> Result<[u8; 32]> {
        let agent = self.agent.as_ref().ok_or(Error::Storage("agent missing"))?;
        self.verify_project()?;
        self.agent_jobs_owner
            .as_ref()
            .ok_or(Error::Denied(
                "startup retry requires the original local Actor",
            ))?
            .preflight_bound_input(agent)?;
        let files = !last.tool_records.is_empty();
        let matches_tools = match self.tools.mode {
            aw::ToolMode::Off => !files,
            aw::ToolMode::ReadOnly | aw::ToolMode::Workspace => {
                files
                    && self.tools.root.canonicalize()?
                        == self.stored()?.binding.tool_root.canonicalize()?
            }
            _ => false,
        };
        if !matches_tools
            || !self.next_turn_options.is_empty()
            || super::compaction_cli::Command::Ensure
                .requested(&self.initial_compaction, &self.settings.profile)
            || self.account_selector.is_some()
        {
            return Err(Error::Denied(
                "startup retry requires the original direct Agent and Tool settings",
            ));
        }
        #[cfg(feature = "routing")]
        if self.uses_routed_prompt()? {
            return Err(Error::Denied("startup retry cannot select a route"));
        }
        let selected = agent.default_selection()?;
        if files {
            agent.tool_retry_projection(&selected, last.id)
        } else {
            agent.opening_retry_projection(&selected, &last.prompt)
        }
    }

    pub(super) fn prepare_startup_retry(&mut self, turn: u64) -> Result<(String, PromptSource)> {
        let (prompt, source) = self.prepare_opening_retry(turn, true)?;
        let PromptSource::DueRetry(due) = &source else {
            return Err(Error::Protocol("startup retry requires a due claim"));
        };
        if due.claim.operation().routing_operation_id.is_some() || self.agent_jobs_owner.is_none() {
            return Err(Error::Denied(
                "startup retry requires a direct, bound Agent",
            ));
        }
        if prompt.len() > crate::config::MAX_PROMPT_BYTES {
            return Err(Error::Limit("prompt exceeds 128 KiB"));
        }
        Ok((prompt, source))
    }

    pub(super) fn prepare_opening_retry(
        &mut self,
        turn: u64,
        startup: bool,
    ) -> Result<(String, PromptSource)> {
        self.ensure_retry_agent()?;
        let last = self.retry_candidate(turn, startup)?;
        let saved = self.stored()?;
        let handle = saved.retry_handle(&self.file_config)?;
        let claim = if startup {
            let proof = self.startup_projection(last)?;
            if last.tool_records.is_empty() {
                handle.claim_startup_retry(turn, proof)?
            } else {
                handle.claim_tool_retry(turn, proof)?
            }
        } else {
            handle.claim_pending_retry(turn, "native-foreground", retry_clock()?)?
        }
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
        if due.claim.tool_turn() != Some(turn) {
            self.fork_for_retry(op)?;
        }
        Ok((op.prompt.clone(), PromptSource::DueRetry(due)))
    }

    pub(super) fn show_control(
        &self,
        action: &str,
        turn: u64,
        key: &str,
        feedback: &mut tui::feedback::Feedback,
    ) -> Result<()> {
        let status = control_status(self.stored()?, action, key, turn, true)?;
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
        let sent = enqueue(self.stored()?, owner, key, text, source)?;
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

    pub(super) fn show_delivery(
        &self,
        key: &str,
        feedback: &mut tui::feedback::Feedback,
    ) -> Result<()> {
        use aw_store::inputs::Status;
        let (add, send) = keys("queue", key)?;
        let status = self.stored()?.handle.followup_delivery(
            &add,
            &send,
            self.pending_writer_epoch()?,
        )?;
        let (label, run) = match status {
            Status::Pending => ("Pending", None),
            Status::Held => ("Held", None),
            Status::Claimed => ("Claimed", None),
            Status::Accepted(run) => ("Accepted · delivery not finalized", run),
            Status::Settled(run) => ("Settled", Some(run)),
            Status::Withdrawn => ("Withdrawn", None),
            Status::Superseded => ("Superseded · replacement is a different submission", None),
            Status::Inspection(run) => ("Inspection required · do not resend", run),
        };
        feedback.line(format_args!("Original input · {key} · {label}"));
        if let Some(run) = run {
            feedback.line(format_args!("{}", describe_execution(run)));
        }
        Ok(())
    }

    pub(super) fn pending_writer_epoch(&self) -> Result<u64> {
        let saved = self.stored()?;
        // A live Actor cannot adopt a newer writer epoch. A dormant Agent
        // needs no runtime or model selection to manage its mailbox.
        if let Some(owner) = &self.agent_jobs_owner {
            let (actor, session, branch, _, epoch) = owner.bound_peer_scope();
            if actor != &saved.actor
                || session != saved.handle.session_id()
                || branch != saved.handle.branch()?.id
            {
                return Err(Error::Conflict("Queue owner differs from the saved Agent"));
            }
            return Ok(epoch);
        }
        let workspace = saved
            .store
            .session(&saved.actor, saved.handle.session_id())?
            .workspace_id;
        Ok(saved
            .store
            .workspace_writer(&saved.actor, None, &workspace)?
            .writer_epoch)
    }

    pub(super) fn pull_pending_prompt(
        &self,
        args: &str,
        feedback: &mut tui::feedback::Feedback,
    ) -> Result<String> {
        let fields = args.split_whitespace().take(5).collect::<Vec<_>>();
        let (action, id, revision) = match fields.as_slice() {
            ["recover", action @ ("steer" | "interrupt"), turn, key] => {
                let intent = control_intent(action, number(turn)?)?;
                let (add, send) = keys(action, key)?;
                self.verify_project()?;
                let text = self.stored()?.handle.stale_control_draft(
                    &add,
                    &send,
                    &intent,
                    self.pending_writer_epoch()?,
                )?;
                feedback.line(format_args!(
                    "Unused {action} {key} from Turn {turn} · unsent draft only · receipts and inspection holds unchanged."
                ));
                return Ok(text);
            }
            [action @ ("pull" | "recover" | "saved"), id, revision] => (*action, *id, *revision),
            _ => {
                return Err(Error::Config(
                    "/pending pull ID REV, /pending saved ID REV, /pending recover ID REV or /pending recover steer|interrupt TURN KEY".into(),
                ))
            }
        };
        let revision = number(revision)?;
        let handle = &self.stored()?.handle;
        let epoch = self.pending_writer_epoch()?;
        let text = match action {
            "saved" => handle.saved_input_draft(id,revision,epoch)?,
            "recover" => handle.recover_unstarted_input(id, revision, epoch)?,
            _ => handle.pull_pending_input(id, revision, epoch)?,
        };
        feedback.line(format_args!(
            "Unsent Agent draft · reopen with /pending saved {} {revision}",
            terminal::safe_text(id)
        ));
        Ok(text)
    }

    pub(super) fn prepare_pending_prompt(&mut self, args: &str) -> Result<(String, PromptSource)> {
        let mut parts = args.split_whitespace();
        let (label, sent) = match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some("retry"), Some(turn), None, None) => {
                return self.prepare_opening_retry(number(turn)?, false)
            }
            (Some("run"), Some(key), Some(id), None) => {
                let sent = queued_prompt(self.stored()?, key)?;
                let queue = sent.queue();
                if queue.state != QueueState::Pending
                    || queue.revision != 1
                    || queue.request_id != id
                {
                    return Err(Error::Conflict(
                        "expected the original unedited pending Input; check /pending show KEY",
                    ));
                }
                (format!("Queued input · {key}"), sent)
            }
            (Some("run-id"), Some(id), Some(revision), None) => {
                let revision = number(revision)?;
                let sent = self
                    .stored()?
                    .handle
                    .pending_followup_revision(id, revision)?;
                (
                    format!("Queued input · {} rev {revision}", terminal::safe_text(id)),
                    sent,
                )
            }
            _ => {
                return Err(Error::Config(
                    "/pending run KEY ID, /pending run-id ID REV or /pending retry TURN".into(),
                ))
            }
        };
        Ok((label, PromptSource::Queued(Box::new(sent))))
    }
}

pub(super) fn number(s: &str) -> Result<u64> {
    s.parse::<u64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| Error::Config("Expected a positive revision or Turn number".into()))
}

pub(super) fn show_changed_revision(
    id: &str,
    revision: u64,
    feedback: &mut tui::feedback::Feedback,
) {
    feedback.line(format_args!(
        "The original key cannot run an edited or moved input. Check order with /pending or the original content's status with /pending delivery KEY."
    ));
    feedback.line(format_args!(
        "Run once with the current model if eligible: /pending run-id {} {revision}",
        terminal::safe_text(id)
    ));
}

pub(super) fn describe_execution(run: aw_store::InputExecution) -> String {
    let mut description = format!(
        "Turn {} · {:?} · {:?}",
        run.turn, run.status, run.attachment
    );
    if run.provider_dispatch_unknown {
        description.push_str(" · provider usage unknown");
    }
    description.push_str(answer_status(run.status));
    description
}

fn answer_status(status: aw_store::TurnStatus) -> &'static str {
    use aw_store::TurnStatus::*;
    match status {
        Running | Completed => "",
        Failed | Incomplete | Interrupted | Cancelled => " · no confirmed answer",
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
        feedback.line(format_args!(
            "Turn {turn} · {status:?} · {attachment:?}{}",
            answer_status(status)
        ));
    } else if item.state == QueueState::Pending && item.revision == 1 {
        feedback.line(format_args!(
            "Run once with the current model: /pending run {key} {}",
            terminal::safe_text(&item.request_id)
        ));
    } else if item.state == QueueState::Pending {
        show_changed_revision(&item.request_id, item.revision, feedback);
    } else {
        feedback.line(format_args!(
            "No confirmed execution result for the original Input. Check /pending for delivery by ID."
        ));
    }
}
