//! Drive a keyed Input on the same Agent that owns foreground web prompts.
use super::*;
use crate::actor_owner::Service;
use aw_agent_core::ProviderSelection;
use aw_store::{
    ActorQueueView, PreparedAgentSend, PublishedFollowup, QueueAdmission, QueueDriverInput,
    QueueExecutionPermit,
};
use tokio::sync::OwnedMutexGuard;

pub(super) fn send(
    host: &AppInner,
    request: PreparedAgentSend,
    owner: Service,
) -> Result<ActorQueueView> {
    let session = &host.session;
    // The socket pins Control. Never wait here for a Session change that needs that binding.
    let _admission = session
        .admission
        .try_lock()
        .map_err(|_| Error::Conflict("Session admission is busy"))?;
    if host.shutdown.is_cancelled() {
        return Err(Error::Unavailable("local owner stopped"));
    }
    if lock(&host.context_job)
        .as_ref()
        .is_some_and(|job| job.result.is_none())
    {
        return Err(Error::Conflict("context generation is active"));
    }
    {
        let state = lock(&session.state);
        if state.running.is_some() || state.snapshot.needs_reconciliation {
            return Err(Error::Conflict(
                "foreground Agent is busy or needs inspection",
            ));
        }
    }
    let agent = session
        .agent
        .clone()
        .try_lock_owned()
        .map_err(|_| Error::Conflict("foreground Agent is busy"))?;
    let persistent = lock(&session.persistence)
        .clone()
        .ok_or(Error::Unavailable("no persistent foreground Agent"))?;
    if agent
        .execution_binding()
        .is_none_or(|binding| binding.canonical_ref() != request.agent_ref())
        || persistent.handle.session_id() != request.session_id()
        || persistent.handle.branch()?.id != request.branch_id()
    {
        return Err(Error::Conflict("foreground Agent binding changed"));
    }
    owner.verify_rpc_agent(&agent)?;
    let selection = agent.default_selection()?;
    let runtime = tokio::runtime::Handle::try_current()
        .map_err(|_| Error::Unavailable("foreground executor unavailable"))?;

    let receipt = owner.accept_bound_send(&request, agent.next_turn_id())?;
    if host.shutdown.is_cancelled() {
        return Ok(receipt);
    }
    let input = Input {
        agent,
        owner: Arc::new(owner),
        request: Source::Direct(Box::new(request)),
        selection,
    };
    if let Ok(running) = input.start(host) {
        let session = session.clone();
        runtime.spawn(async move {
            let (result, saved) = running.finish(&session, persistent).await;
            session.settle(None, result, saved);
        });
    }
    Ok(receipt)
}

#[derive(Clone)]
pub(super) struct SubmittedFollowup {
    key: String,
    authority: Authority,
}

/// Keep the Send and registration together while the original foreground Turn can still hand off.
pub(super) fn publish_followup(
    app: &AppState,
    run_id: u64,
    turn_id: u64,
    instance: &str,
    key: &str,
    publish: impl FnOnce() -> Result<aw_store::AgentInputMutationReceipt>,
) -> Result<aw_store::AgentInputMutationReceipt> {
    let session = &app.0.session;
    let _admission = session
        .admission
        .try_lock()
        .map_err(|_| Error::Conflict("Session admission is busy"))?;
    {
        let state = lock(&session.state);
        let live = matches!(&state.running, Some(ForegroundRun::Web {receipt,owner:Some(_),cancel,..}) if *receipt == run_id && !cancel.is_cancelled());
        if !live
            || state.snapshot.instance != instance
            || state
                .snapshot
                .pending
                .as_ref()
                .and_then(|p| p.steer.as_ref())
                .is_none_or(|target| target.turn_id != turn_id)
        {
            return Err(Error::Conflict(
                "original foreground Turn is no longer active",
            ));
        }
    }
    if !auth_alive(app) {
        return Err(Error::Denied("browser access expired"));
    }
    let receipt = publish()?;
    if receipt.operation == aw_store::AgentInputMutationOperation::Send
        && receipt.state == aw_store::AgentInputMutationState::Applied
    {
        let mut state = lock(&session.state);
        if let Some(ForegroundRun::Web { followups, .. }) = &mut state.running {
            if !followups.iter().any(|pending| pending.key == key) {
                followups.push(SubmittedFollowup {
                    key: key.to_owned(),
                    authority: app.1,
                });
            }
        }
    }
    Ok(receipt)
}

fn prepare_followup(
    app: &AppState,
    agent: OwnedMutexGuard<Agent>,
    owner: Arc<Service>,
    selection: ProviderSelection,
    publication: PublishedFollowup,
    after: u64,
) -> Result<Input> {
    if !auth_alive(app)
        || lock(&app.0.session.state).snapshot.needs_reconciliation
        || agent.needs_reconciliation()
    {
        return Err(Error::Denied(
            "foreground Agent is unavailable or requires inspection",
        ));
    }
    if agent
        .execution_binding()
        .is_none_or(|binding| binding.canonical_ref() != publication.agent_ref())
        || publication.after() != Some(after)
        || publication.queue().state != aw_store::QueueState::Pending
        || publication.queue().revision != 1
    {
        return Err(Error::Conflict(
            "original Followup is no longer pristine and pending",
        ));
    }
    let default = agent.default_selection()?;
    if selection.identity() != default.identity() || !selection.same_account_registration(&default)
    {
        return Err(Error::Denied("original provider selection changed"));
    }
    selection.revalidate()?;
    owner.verify_rpc_agent(&agent)?;
    Ok(Input {
        agent,
        owner,
        selection,
        request: Source::Followup(Box::new(publication), app.clone()),
    })
}

/// Publish the original Turn, then claim only its deliberately queued browser Followups.
pub(super) async fn settle_web(
    app: &AppState,
    run_id: u64,
    mut result: Result<Turn>,
    mut saved: Option<SavedSelection>,
    persistent: PersistentSession,
    owner: Arc<Service>,
    selected: ProviderSelection,
) {
    let session = &app.0.session;
    let mut admission = session.admission.lock().await;
    let mut receipt = Some(run_id);
    let after = result.as_ref().ok().map(|t| t.id);
    let followups = {
        let mut state = lock(&session.state);
        match &mut state.running {
            Some(ForegroundRun::Web {
                receipt,
                cancel,
                followups,
                ..
            }) if *receipt == run_id && !cancel.is_cancelled() => std::mem::take(followups),
            _ => Vec::new(),
        }
    };
    for item in followups {
        let can_continue = saved.is_some() && result.as_ref().is_ok_and(Turn::can_advance_queue);
        session.settle(receipt, result, saved);
        if !can_continue {
            return;
        }
        let Some(original) = after else {
            return;
        };
        let browser = AppState(app.0.clone(), item.authority);
        let original_owner = owner.clone();
        let selection = selected.clone();
        let store = persistent.store.clone();
        // The admission guard keeps projection/view changes out of the handoff. An
        // unrelated mailbox head or a lost authority leaves the publication Pending.
        let agent = session.agent.clone().lock_owned().await;
        let claimed = tokio::task::spawn_blocking(move || {
            let binding = agent
                .execution_binding()
                .ok_or(Error::Conflict("foreground Agent changed"))?;
            let publication = store
                .published_followup(agent.actor(), binding.canonical_ref(), &item.key)?
                .ok_or(Error::Conflict("original Followup publication unavailable"))?;
            prepare_followup(
                &browser,
                agent,
                original_owner,
                selection,
                publication,
                original,
            )?
            .start(&browser.0)
        })
        .await;
        let Ok(Ok(running)) = claimed else {
            return;
        };
        drop(admission);
        (result, saved) = running.finish(session, persistent.clone()).await;
        receipt = None;
        admission = session.admission.lock().await;
    }
    session.settle(receipt, result, saved);
}

/// Explicitly resume one original Pending publication on this already-selected durable Agent.
pub(super) fn resume_followup(
    app: &AppState,
    receipt: &aw_store::WebReceipt,
    publication: PublishedFollowup,
    expected_instance: &str,
    expected_revision: u64,
) -> Result<()> {
    let session = &app.0.session;
    let _admission = session
        .admission
        .try_lock()
        .map_err(|_| Error::Conflict("Session admission is busy"))?;
    if !auth_alive(app) {
        return Err(Error::Denied("browser access expired"));
    }
    if lock(&app.0.context_job)
        .as_ref()
        .is_some_and(|job| job.result.is_none())
    {
        return Err(Error::Conflict("context generation is active"));
    }
    let persistence = lock(&session.persistence)
        .clone()
        .ok_or(Error::Conflict("original saved Agent is not active"))?;
    {
        let state = lock(&session.state);
        if state.running.is_some()
            || state.snapshot.needs_reconciliation
            || state.snapshot.instance != expected_instance
            || state.snapshot.revision != expected_revision
            || state.snapshot.saved.as_ref().is_none_or(|saved| {
                saved.session_id != receipt.session_id || saved.branch_id != receipt.branch_id
            })
        {
            return Err(Error::Conflict(
                "original idle browser view changed or requires inspection",
            ));
        }
    }
    let actor_input = receipt
        .input_id
        .as_deref()
        .ok_or(Error::Denied("original web Actor Input unavailable"))?;
    let turn = receipt
        .turn_id
        .filter(|_| receipt.state == "settled")
        .ok_or(Error::Conflict("original web Turn is not settled"))?;
    if persistence.handle.session_id() != receipt.session_id
        || persistence.handle.branch()?.id != receipt.branch_id
    {
        return Err(Error::Conflict("original Agent is not active"));
    }
    let fact =
        persistence
            .store
            .actor_input_fact(&persistence.actor, &receipt.session_id, actor_input)?;
    let binding = fact
        .web
        .ok_or(Error::Denied("original web Input binding unavailable"))?;
    let agent = session
        .agent
        .clone()
        .try_lock_owned()
        .map_err(|_| Error::Conflict("foreground Agent is busy"))?;
    if binding.run_id != receipt.run_id
        || fact.admission.turn_id != turn
        || fact.admission.session_id != receipt.session_id
        || fact.admission.branch_id != receipt.branch_id
    {
        return Err(Error::Denied("original web Turn binding changed"));
    }
    let selected = agent
        .provider_accounts()
        .select_exact(&persistence.actor, &binding.identity)?;
    let owner = super::prompt_input::bound_owner(&app.0, &agent, &persistence, &receipt.branch_id)?
        .ok_or(Error::Conflict(
            "original Agent has no eligible foreground owner",
        ))?;
    let runtime = tokio::runtime::Handle::try_current()
        .map_err(|_| Error::Unavailable("foreground executor unavailable"))?;
    let input = prepare_followup(app, agent, Arc::new(owner), selected, publication, turn)?;
    // A terminal Turn with an unresolved effect cannot settle its original Actor
    // Input until inspection. Close only that exact fact, on deliberate Resume.
    use aw_store::InputAdmissionState::{Dispatching, Settled};
    match fact.state {
        Settled => {}
        Dispatching => {
            persistence.store.actor_input_transition(
                &persistence.actor,
                &fact.admission,
                Dispatching,
                Settled,
            )?;
        }
        _ => return Err(Error::Conflict("original Actor Input is not settled")),
    }
    let running = input.start(&app.0)?;
    let session = session.clone();
    runtime.spawn(async move {
        let (result, saved) = running.finish(&session, persistence).await;
        session.settle(None, result, saved);
    });
    Ok(())
}

/// Keep the original receiver and provider selection across transient root/Store contention.
struct Input {
    agent: OwnedMutexGuard<Agent>,
    owner: Arc<Service>,
    request: Source,
    selection: ProviderSelection,
}

enum Source {
    Direct(Box<PreparedAgentSend>),
    Followup(Box<PublishedFollowup>, AppState),
}

impl Source {
    fn request_id(&self) -> &str {
        match self {
            Self::Direct(send) => send.request_id(),
            Self::Followup(sent, _) => &sent.queue().request_id,
        }
    }

    fn driver_input(&self) -> QueueDriverInput<'_> {
        match self {
            Self::Direct(send) => QueueDriverInput::Direct(send),
            Self::Followup(sent, _) => QueueDriverInput::Followup(sent),
        }
    }
}

struct Running {
    input: Input,
    admission: QueueAdmission<QueueExecutionPermit>,
    cancel: CancellationToken,
}

impl Running {
    async fn finish(
        self,
        session: &Arc<Session>,
        persistent: PersistentSession,
    ) -> (Result<Turn>, Option<SavedSelection>) {
        let result =
            std::panic::AssertUnwindSafe(self.input.drive(self.admission, self.cancel, session))
                .catch_unwind()
                .await
                .unwrap_or(Err(Error::Storage(
                    "foreground execution panicked; inspect original Input",
                )));
        let saved = tokio::task::spawn_blocking(move || saved_selection(&persistent))
            .await
            .ok()
            .and_then(Result::ok);
        (result, saved)
    }
}

impl Input {
    fn start(self, host: &AppInner) -> Result<Running> {
        let admission = self.admit(&host.session)?;
        if matches!(admission, QueueAdmission::Idle) {
            return Err(Error::Conflict(
                "original Input is not the current queue head",
            ));
        }
        let cancel = CancellationToken::new();
        let mut state = lock(&host.session.state);
        state.running = Some(ForegroundRun::Input {
            owner: self.owner.clone(),
            cancel: cancel.clone(),
        });
        if host.shutdown.is_cancelled() {
            cancel.cancel();
        }
        host.session.changed(&mut state.snapshot);
        Ok(Running {
            input: self,
            admission,
            cancel,
        })
    }

    fn revalidate(&self) -> Result<()> {
        if matches!(&self.request, Source::Followup(_, app) if !auth_alive(app)) {
            return Err(Error::Denied("original browser access expired"));
        }
        self.selection.revalidate()
    }

    fn admit(&self, session: &Session) -> Result<QueueAdmission<QueueExecutionPermit>> {
        self.revalidate()?;
        let claim = self.owner.admit_for_driver(
            &self.agent,
            self.selection.identity(),
            self.request.driver_input(),
        );
        if claim.is_err() {
            // A failed handoff after a committed claim needs inspection before another web prompt.
            let custody = self.owner.queue_fact(self.request.request_id());
            if custody.map_or(true, |fact| {
                matches!(
                    fact.state,
                    aw_store::QueueState::Claimed | aw_store::QueueState::Accepted
                )
            }) {
                let mut state = lock(&session.state);
                state.snapshot.needs_reconciliation = true;
                state.snapshot.last_error = Some("Actor Input claim requires inspection".into());
                session.changed(&mut state.snapshot);
            }
        }
        claim
    }

    async fn drive(
        mut self,
        mut admission: QueueAdmission<QueueExecutionPermit>,
        token: CancellationToken,
        session: &Arc<Session>,
    ) -> Result<Turn> {
        let mut delay = Duration::from_millis(50);
        let permit = loop {
            let root = match admission {
                QueueAdmission::Claimed(permit) => break permit,
                QueueAdmission::Idle => {
                    return Err(Error::Conflict(
                        "original Input is no longer the next queue entry",
                    ))
                }
                QueueAdmission::Deferred(root) => Some(root),
                QueueAdmission::StoreBusy(_) => None,
            };
            let wait = root
                .as_ref()
                .and_then(aw_store::QueueRootWait::renewal_delay)
                .map_or(delay, |remaining| remaining.min(Duration::from_secs(30)));
            tokio::select! {
                _ = token.cancelled() => return Err(Error::Cancelled),
                _ = tokio::time::sleep(wait) => {}
            }
            let root = match root {
                Some(wait) if wait.renewal_delay().is_some() => {
                    self.revalidate()?;
                    admission = QueueAdmission::Deferred(wait);
                    continue;
                }
                ready => ready,
            };
            delay = (delay * 2).min(Duration::from_secs(1));
            let receiver = session.clone();
            let (input, next) = tokio::task::spawn_blocking(move || {
                let next = self.revalidate().and_then(|()| {
                    if let Some(root) = root {
                        if root.blocked()? {
                            return Ok(QueueAdmission::Deferred(root));
                        }
                    }
                    self.admit(&receiver)
                });
                (self, next)
            })
            .await
            .map_err(|_| Error::Storage("foreground admission worker failed"))?;
            self = input;
            admission = next?;
        };
        if matches!(&self.request, Source::Followup(..))
            && (token.is_cancelled() || self.revalidate().is_err())
        {
            let (_, session_id, _, _, _) = self.owner.bound_peer_scope();
            let input = aw_store::queued_input_request_id(session_id, self.request.request_id());
            lock(&session.state).snapshot.needs_reconciliation = true;
            self.owner.withdraw_unstarted_input(&input)?;
            return Err(Error::Denied(
                "claimed Followup lost execution authority; inspect original Input",
            ));
        }
        drop(self.request);
        let result = permit
            .run(self.owner.run_once_selected_with_cancel(
                &mut self.agent,
                &self.selection,
                token,
                |_| Ok(()),
            ))
            .await
            .and_then(|turn| turn.ok_or(Error::Storage("claimed Input did not produce its Turn")));
        if result.is_err() || self.agent.needs_reconciliation() {
            lock(&session.state).snapshot.needs_reconciliation = true;
        }
        result
    }
}
