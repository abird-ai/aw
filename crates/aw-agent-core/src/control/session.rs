//! A managed binding owns one Agent. Its controller remains independently usable.
use super::*;
use crate::agent::submission::{callbacks, previews, Events};
use crate::{Checkpoint, HistoryState, ProviderSelection, RequestJournal, TurnJournal};

/// Select an existing owner explicitly. No journal is inferred from account or model.
pub enum SessionJournal {
    Memory,
    /// Keep an already installed journal and its exact history and permissions.
    Attached,
    Recorded(HistoryState, Arc<dyn TurnJournal>),
    /// Enroll *only* this owner for frozen public request disclosure.
    Requests(HistoryState, Arc<dyn RequestJournal>),
}

/// An owner binds its client to the actual journal and controller, not a
/// caller-supplied Session name. No database or network access is implied.
pub trait SessionInputs {
    type Client: Clone;
    fn bind(self, access: SessionAccess) -> Result<Self::Client>;
}

/// Independent, authenticated access to the actual review owner.
pub trait SessionApprovals {
    type Client: Clone;
    fn bind(self, access: SessionAccess) -> Result<Self::Client>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalDecision {
    ApproveOnce,
    Deny,
}

/// A verifier, not a grant. Adapters must also reauthorize each operation
/// inside their own publication boundary. Clients never retain the Agent.
#[derive(Clone)]
pub struct SessionAccess {
    controller: AgentSessionController,
    scope: crate::InvocationScope,
    incarnation: String,
    site: String,
    lifetime: std::sync::Weak<()>,
}
impl SessionAccess {
    pub fn principal(&self) -> &PrincipalId {
        &self.controller.principal
    }
    pub fn writer_epoch(&self) -> Option<u64> {
        self.controller.writer_epoch.map(NonZeroU64::get)
    }
    pub fn scope(&self) -> &crate::InvocationScope {
        &self.scope
    }
    pub fn incarnation(&self) -> &str {
        &self.incarnation
    }
    pub fn site(&self) -> &str {
        &self.site
    }
    pub fn check(&self) -> Result<()> {
        self.lifetime
            .upgrade()
            .ok_or(Error::Conflict("Session client detached"))?;
        self.controller.verify_current_binding()
    }
}

pub struct BoundInputs<I>(I);
pub struct BoundApprovals<A>(A);
pub struct Session<V, I = (), A = ()> {
    approvals: A,
    inputs: I,
    lifetime: Arc<()>,
    controller: AgentSessionController,
    agent: Agent,
    verify: V,
    pin: JournalPin,
}

struct JournalPin {
    scope: Option<crate::InvocationScope>,
    incarnation: Option<String>,
}
impl JournalPin {
    fn check(&self, agent: &Agent) -> Result<()> {
        if self.scope != agent.journal_scope()?
            || self.incarnation.as_deref() != agent.journal_owner_incarnation()
        {
            return Err(Error::Conflict("attached Session journal changed"));
        }
        Ok(())
    }
}

/// One-shot registration. The controller remains the independent Stop port.
pub struct HookedController {
    controller: AgentSessionController,
    hooks: crate::Hooks,
}
impl HookedController {
    pub fn attach<V>(
        self,
        mut agent: Agent,
        journal: SessionJournal,
        verify: V,
    ) -> Result<Session<V>>
    where
        V: Fn(&ActorMessage, u64) -> Result<()> + Send + Sync,
    {
        agent.register_hooks(self.hooks)?;
        self.controller.attach(agent, journal, verify)
    }
}

impl AgentSessionController {
    pub fn with_hooks(&self, hooks: crate::Hooks) -> Result<HookedController> {
        self.verify_current_binding()?;
        hooks.validate()?;
        if hooks.release.reviews() {
            return Err(Error::Unavailable(
                "finish review requires direct text execution",
            ));
        }
        Ok(HookedController {
            controller: self.clone(),
            hooks,
        })
    }

    pub fn attach<V>(
        &self,
        mut agent: Agent,
        journal: SessionJournal,
        verify: V,
    ) -> Result<Session<V>>
    where
        V: Fn(&ActorMessage, u64) -> Result<()> + Send + Sync,
    {
        self.verify_current_binding()?;
        match journal {
            SessionJournal::Attached if agent.is_journaled() => {}
            SessionJournal::Attached => {
                return Err(Error::Conflict("no installed Session journal"))
            }
            _ if agent.is_journaled() => {
                return Err(Error::Conflict("cannot replace an attached journal"))
            }
            SessionJournal::Memory => {}
            _ if !agent.turns().is_empty() || agent.needs_reconciliation() => {
                return Err(Error::Conflict("cannot replace live Agent history"))
            }
            SessionJournal::Recorded(state, owner) => agent.load_history(state, Some(owner))?,
            SessionJournal::Requests(state, owner) => {
                agent.load_history_with_requests(state, owner)?
            }
        }
        self.check_agent_binding(&agent)?;
        Ok(Session {
            inputs: (),
            approvals: (),
            lifetime: Arc::new(()),
            controller: self.clone(),
            pin: JournalPin {
                scope: agent.journal_scope()?,
                incarnation: agent.journal_owner_incarnation().map(str::to_owned),
            },
            agent,
            verify,
        })
    }

    /// Scoped adapter for hosts that already own the Agent, journal and queue permit.
    pub fn drive<'a>(
        &'a self,
        agent: &'a mut Agent,
        selection: Option<&'a ProviderSelection>,
        verify: &'a ClaimedInputVerification<'a>,
    ) -> TurnDrive<'a, Managed<'a>> {
        TurnDrive {
            agent,
            selection,
            owner: Managed {
                controller: self,
                pin: None,
                verify,
                #[cfg(feature = "realtime")]
                live: None,
            },
            cancel: None,
            request: None,
            event: |_| Ok(()),
            delivery: None,
        }
    }
}

impl<V, A> Session<V, (), A> {
    pub fn with_inputs<S: SessionInputs>(
        self,
        service: S,
    ) -> Result<Session<V, BoundInputs<S::Client>, A>> {
        let inputs = BoundInputs(service.bind(self.access()?)?);
        Ok(Session {
            controller: self.controller,
            agent: self.agent,
            pin: self.pin,
            verify: self.verify,
            lifetime: self.lifetime,
            inputs,
            approvals: self.approvals,
        })
    }
}

impl<V, I> Session<V, I> {
    pub fn with_approvals<S: SessionApprovals>(
        self,
        service: S,
    ) -> Result<Session<V, I, BoundApprovals<S::Client>>> {
        let approvals = BoundApprovals(service.bind(self.access()?)?);
        Ok(Session {
            controller: self.controller,
            agent: self.agent,
            pin: self.pin,
            verify: self.verify,
            lifetime: self.lifetime,
            inputs: self.inputs,
            approvals,
        })
    }
}
impl<V, I, A: Clone> Session<V, I, BoundApprovals<A>> {
    pub fn approvals(&self) -> A {
        self.approvals.0.clone()
    }
}

impl<V, I: Clone, A> Session<V, BoundInputs<I>, A> {
    pub fn inputs(&self) -> I {
        self.inputs.0.clone()
    }
}

impl<V, I, A> Session<V, I, A> {
    pub(crate) fn access(&self) -> Result<SessionAccess> {
        self.pin.check(&self.agent)?;
        self.controller.check_agent_binding(&self.agent)?;
        Ok(SessionAccess {
            controller: self.controller.clone(),
            scope: self
                .pin
                .scope
                .clone()
                .ok_or(Error::Unavailable("service requires a scoped journal"))?,
            incarnation: self
                .pin
                .incarnation
                .clone()
                .ok_or(Error::Unavailable("service requires an owner incarnation"))?,
            site: self.agent.tool_execution_site().to_owned(),
            lifetime: Arc::downgrade(&self.lifetime),
        })
    }
}

impl<V: Fn(&ActorMessage, u64) -> Result<()> + Send + Sync, I, A> Session<V, I, A> {
    /// A private, in-process view. Does not take the drive or disclose Tool data.
    pub fn watch(&mut self) -> Result<watcher::Watch> {
        self.pin.check(&self.agent)?;
        self.controller.check_agent_binding(&self.agent)?;
        watcher::Watch::new(
            &mut self.agent,
            &self.controller,
            Arc::downgrade(&self.lifetime),
        )
    }

    #[cfg(feature = "realtime")]
    pub fn conversation<'a>(
        &'a mut self,
        selected: &'a ProviderSelection,
    ) -> realtime::Builder<'a> {
        realtime::Builder::new(&mut self.agent, &self.controller, selected, &self.verify)
    }

    pub fn controller(&self) -> &AgentSessionController {
        &self.controller
    }

    pub fn turn<'a>(&'a mut self, selection: &'a ProviderSelection) -> TurnDrive<'a, Managed<'a>> {
        let mut drive = self
            .controller
            .drive(&mut self.agent, Some(selection), &self.verify);
        drive.owner.pin = Some(&self.pin);
        drive
    }

    pub async fn discard_after_inspection(&mut self, note: &str) -> Result<()> {
        self.pin.check(&self.agent)?;
        self.controller
            .discard_after_inspection(&mut self.agent, note)
            .await
    }
}

pub struct Managed<'a> {
    controller: &'a AgentSessionController,
    pin: Option<&'a JournalPin>,
    verify: &'a ClaimedInputVerification<'a>,
    #[cfg(feature = "realtime")]
    live: Option<Live<'a>>,
}

#[cfg(feature = "realtime")]
struct Live<'a> {
    _lease: Arc<realtime::Lease>,
    end: &'a CancellationToken,
    playback: &'a mut Option<CancellationToken>,
}

#[derive(Default)]
struct Request {
    options: crate::TurnOptions,
    immediate: Option<(NonZeroU64, String)>,
}

async fn cancelled(stop: Option<&CancellationToken>) {
    match stop {
        Some(stop) => stop.cancelled().await,
        None => std::future::pending().await,
    }
}

#[must_use = "select run_next or resume to drive a Turn"]
pub struct TurnDrive<'a, O, E = Events, D = Events> {
    agent: &'a mut Agent,
    selection: Option<&'a ProviderSelection>,
    cancel: Option<&'a CancellationToken>,
    owner: O,
    request: Option<Box<Request>>,
    event: E,
    delivery: Option<D>,
}

impl Agent {
    /// Direct continuation has no mailbox and cannot claim managed work.
    pub fn turn<'a>(&'a mut self, selection: &'a ProviderSelection) -> TurnDrive<'a, ()> {
        TurnDrive {
            agent: self,
            selection: Some(selection),
            cancel: None,
            owner: (),
            request: None,
            event: |_| Ok(()),
            delivery: None,
        }
    }
}

impl<'a, O, E, D> TurnDrive<'a, O, E, D> {
    pub fn cancel_on(mut self, stop: &'a CancellationToken) -> Self {
        self.cancel = Some(stop);
        self
    }

    /// Lifecycle observer, independent of the preview or combined output sink.
    pub fn on_event<F: FnMut(&AgentEvent) -> Result<()> + Send>(
        self,
        event: F,
    ) -> TurnDrive<'a, O, F, D> {
        TurnDrive {
            agent: self.agent,
            selection: self.selection,
            cancel: self.cancel,
            owner: self.owner,
            request: self.request,
            event,
            delivery: self.delivery,
        }
    }

    pub fn on_preview<F: FnMut(&str) -> Result<()> + Send>(
        self,
        preview: F,
    ) -> TurnDrive<'a, O, E, impl FnMut(&AgentEvent) -> Result<()> + Send> {
        self.on_output(previews(preview))
    }

    /// A single mutable sink for lifecycle facts and released previews.
    pub fn on_output<F: FnMut(&AgentEvent) -> Result<()> + Send>(
        self,
        output: F,
    ) -> TurnDrive<'a, O, E, F> {
        TurnDrive {
            agent: self.agent,
            selection: self.selection,
            cancel: self.cancel,
            owner: self.owner,
            request: self.request,
            event: self.event,
            delivery: Some(output),
        }
    }
}

impl<E, D> TurnDrive<'_, (), E, D>
where
    E: FnMut(&AgentEvent) -> Result<()> + Send,
    D: FnMut(&AgentEvent) -> Result<()> + Send,
{
    pub async fn resume(self, checkpoint: &Checkpoint, operation: &str) -> Result<Turn> {
        self.agent
            .resume_reads(
                checkpoint,
                operation,
                self.selection.expect("explicit selection"),
                cancelled(self.cancel),
                callbacks(self.event, self.delivery),
                None,
            )
            .await
    }
}
impl<E, D> TurnDrive<'_, Managed<'_>, E, D>
where
    E: FnMut(&AgentEvent) -> Result<()> + Send,
    D: FnMut(&AgentEvent) -> Result<()> + Send,
{
    /// A request-local contract for an in-memory Session. Recorded Inputs
    /// already pin their own options and reject overrides before a claim.
    #[cfg(feature = "structured-output")]
    pub fn schema(mut self, schema: &crate::OutputSchema) -> Self {
        self.request
            .get_or_insert_with(Default::default)
            .options
            .output_schema = Some(schema.clone());
        self
    }

    /// Claim this exact self-Input on an idle in-memory Session. Never
    /// enqueue its text projection, overtake pending work or retarget it.
    pub fn input(mut self, key: NonZeroU64, input: crate::Input) -> Result<Self> {
        if self.owner.pin.is_none() || self.agent.is_journaled() {
            return Err(Error::Unavailable(
                "immediate Input requires an attached memory Session",
            ));
        }
        let request = self.request.get_or_insert_with(Default::default);
        if request.immediate.is_some() {
            return Err(Error::Conflict("Input already bound"));
        }
        let prompt = input.bind_immediate(&mut request.options)?;
        request.immediate = Some((key, prompt));
        Ok(self)
    }

    pub async fn run_next(mut self) -> Result<Option<Turn>> {
        if let Some(pin) = self.owner.pin {
            pin.check(self.agent)?;
        }
        let controller = self.owner.controller;
        let claim = match self.request.as_deref_mut() {
            Some(Request {
                immediate: Some(_), ..
            }) if self.cancel.is_some_and(CancellationToken::is_cancelled) => {
                return Err(Error::Cancelled)
            }
            Some(request) => match request.immediate.take() {
                Some((key, payload)) => Claim::Immediate(key, payload, &request.options),
                None => Claim::Next(Some(&request.options)),
            },
            None => Claim::Next(None),
        };
        let cancel = async {
            #[cfg(feature = "realtime")]
            if let Some(live) = &self.owner.live {
                return tokio::select! {
                    _ = live.end.cancelled() => (),
                    _ = cancelled(self.cancel) => (),
                };
            }
            cancelled(self.cancel).await
        };
        let result = controller
            .run_claim(
                self.agent,
                self.selection,
                cancel,
                self.owner.verify,
                claim,
                callbacks(self.event, self.delivery),
            )
            .await?;
        #[cfg(feature = "realtime")]
        if let Some(live) = self.owner.live {
            let mut turn = result.ok_or(Error::Conflict("live Input lost its claim"))?;
            if turn.answer().is_some() && !turn.record().needs_reconciliation {
                let generation = CancellationToken::new();
                turn.playback = Some(generation.clone());
                *live.playback = Some(generation);
            }
            return Ok(Some(turn));
        }
        Ok(result)
    }

    pub async fn resume(self, checkpoint: &Checkpoint, operation: &str) -> Result<Turn> {
        if self.request.is_some() {
            return Err(Error::Conflict("resume requires the original request"));
        }
        if let Some(pin) = self.owner.pin {
            pin.check(self.agent)?;
        }
        self.owner
            .controller
            .run_claim(
                self.agent,
                self.selection,
                cancelled(self.cancel),
                self.owner.verify,
                Claim::Resume(checkpoint, operation),
                callbacks(self.event, self.delivery),
            )
            .await?
            .ok_or(Error::Conflict("original claim missing"))
    }
}

#[cfg(feature = "realtime")]
impl<'a> TurnDrive<'a, Managed<'a>> {
    pub(super) fn live(
        mut self,
        key: NonZeroU64,
        prompt: String,
        options: crate::TurnOptions,
        lease: Arc<realtime::Lease>,
        end: &'a CancellationToken,
        playback: &'a mut Option<CancellationToken>,
    ) -> Self {
        self.request = Some(Box::new(Request {
            options,
            immediate: Some((key, prompt)),
        }));
        self.owner.live = Some(Live {
            _lease: lease,
            end,
            playback,
        });
        self
    }
}
