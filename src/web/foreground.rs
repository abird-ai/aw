//! Drive a keyed Input on the same Agent that owns foreground web prompts.
use super::*;
use crate::actor_owner::Service;
use aw_store::{ActorQueueView, PreparedAgentSend, QueueAdmission, QueueExecutionPermit};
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
        request,
        selection,
    };
    let admission = match input.admit(session) {
        Ok(QueueAdmission::Idle) | Err(_) => return Ok(receipt),
        Ok(admission) => admission,
    };
    let token = CancellationToken::new();
    let session = session.clone();
    {
        let mut state = lock(&session.state);
        state.running = Some(ForegroundRun::Input {
            owner: input.owner.clone(),
            cancel: token.clone(),
        });
        if host.shutdown.is_cancelled() {
            token.cancel();
        }
        session.changed(&mut state.snapshot);
    }
    runtime.spawn(async move {
        let run = std::panic::AssertUnwindSafe(input.drive(admission, token, &session))
            .catch_unwind()
            .await;
        let result = run.unwrap_or(Err(Error::Storage(
            "foreground execution panicked; inspect original Input",
        )));
        let saved = tokio::task::spawn_blocking(move || saved_selection(&persistent))
            .await
            .ok()
            .and_then(Result::ok);
        session.settle(None, result, saved);
    });
    Ok(receipt)
}

/// Keep the original receiver and provider selection across transient root/Store contention.
struct Input {
    agent: OwnedMutexGuard<Agent>,
    owner: Arc<Service>,
    request: PreparedAgentSend,
    selection: aw_agent_core::ProviderSelection,
}

impl Input {
    fn admit(&self, session: &Session) -> Result<QueueAdmission<QueueExecutionPermit>> {
        let claim =
            self.owner
                .admit_bound_send(&self.agent, self.selection.identity(), &self.request);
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
            tokio::select! {
                _ = token.cancelled() => return Err(Error::Cancelled),
                _ = tokio::time::sleep(delay) => {}
            }
            delay = (delay * 2).min(Duration::from_secs(1));
            let receiver = session.clone();
            let (input, next) = tokio::task::spawn_blocking(move || {
                let next = self.selection.revalidate().and_then(|()| {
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
