//! Independent, single-use Store releases. No automatic baseline, follow-up or ACK.
use super::{
    callback::fault_frame, discovery, Error, ProcessInvocation, Result, ScopedProcessInvocation,
};
use aw_agent_core::{EventKey, EventTypeRegistry, EventTypeRegistryReader, PrincipalId};
use aw_control::{
    events::EventCheckpoint,
    process_extension::{
        self as wire, Body, DefinitionRef, EventsReadReply, Fault, Reply, Role, Token,
        TypedEventItem,
    },
    AgentRef,
};
use aw_store::{
    AgentAccessEvidence, EventReadAfter, EventReadOutcome, SessionParticipationAction,
    SessionStore, WeakSessionStore,
};
use serde_json::Value;

pub(super) fn event_pin(key: &EventKey<Value>) -> Result<DefinitionRef> {
    let version = key
        .component_version()
        .ok_or(Error::Denied("Process Event requires a pinned Event type"))?;
    let token =
        |s: &str| Token::new(s).map_err(|_| Error::Denied("Event pin is not an ABI 3 label"));
    let definition = DefinitionRef {
        owner: token(key.extension())?,
        role: Role::Event,
        id: token(key.id())?,
        revision: token(version.implementation_revision())?,
        contract_version: version
            .contract_version()
            .try_into()
            .expect("nonzero component contract"),
    };
    Ok(definition)
}

/// Only a standalone host Action. No Handler delivery, current Turn or other
/// release may influence the publication. The host supplies the entire payload.
pub(super) struct Publication {
    pin: DefinitionRef,
    prepared: aw_store::PreparedEventPublication,
}

impl Publication {
    pub(super) fn new(prepared: aw_store::PreparedEventPublication) -> Result<Self> {
        Ok(Self {
            pin: event_pin(prepared.event())?,
            prepared,
        })
    }

    pub(super) async fn reply(
        self,
        id: Token,
        invocation: Token,
        event: &DefinitionRef,
        data: &Body,
        ctx: &ProcessInvocation<'_>,
    ) -> Result<Vec<u8>> {
        if *event != self.pin || data.get() != self.prepared.data() {
            return fault_frame(id, Fault::PermissionDenied);
        }
        let published = match self.prepared.publish(ctx.deadline, ctx.cancellation).await {
            Ok(value) => value,
            Err(Error::Denied(_)) => return fault_frame(id, Fault::PermissionDenied),
            Err(Error::Conflict(_) | Error::Unavailable(_)) => {
                return fault_frame(id, Fault::Unavailable)
            }
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(Error::Timeout) => return Err(Error::Timeout),
            Err(_) => {
                return Err(Error::Transport(
                    "Event outcome uncertain; inspect the host operation",
                ))
            }
        };
        let result = wire::EventsPublishReply {
            invocation,
            event: self.pin,
            id: Token::new(published).map_err(|_| Error::Storage("invalid committed Event ID"))?,
        };
        discovery::frame(&Reply {
            v: wire::ABI,
            id,
            ok: true,
            result: Some(result),
            error: None,
        })
    }
}

/// One original Store, Actor grant, Agent, pinned Event registration and starting position.
/// A peer may ask for fewer rows. A returned cursor needs a fresh host release.
pub struct ReleasedEventPage {
    store: WeakSessionStore,
    reader: EventTypeRegistryReader,
    key: EventKey<Value>,
    actor: PrincipalId,
    agent: AgentRef,
    access: AgentAccessEvidence,
    definition: DefinitionRef,
    after: EventCheckpoint,
    limit: u16,
}

impl ReleasedEventPage {
    pub fn new(
        store: &SessionStore,
        registry: &EventTypeRegistry,
        key: &EventKey<Value>,
        actor: &PrincipalId,
        agent: &AgentRef,
        after: EventCheckpoint,
        limit: u16,
    ) -> Result<Self> {
        if !(1..=wire::MAX_EVENTS).contains(&usize::from(limit)) {
            return Err(Error::Limit("invalid released Event page limit"));
        }
        let reader = registry.reader()?;
        reader.revalidate(key)?;
        let definition = event_pin(key)?;
        let access = store.authorize_agent_access_ref(
            actor,
            agent.as_str(),
            SessionParticipationAction::View,
        )?;
        Ok(Self {
            store: store.downgrade(),
            reader,
            key: key.clone(),
            actor: actor.clone(),
            agent: agent.clone(),
            access,
            definition,
            after,
            limit,
        })
    }

    pub fn definition(&self) -> &DefinitionRef {
        &self.definition
    }

    pub(super) fn permits(&self, event: &DefinitionRef, after: &Token, limit: u16) -> bool {
        event == &self.definition && after.as_str() == self.after.as_str() && limit <= self.limit
    }

    pub(super) async fn reply(
        self,
        id: Token,
        invocation: Token,
        limit: u16,
        ctx: &ProcessInvocation<'_>,
    ) -> Result<Vec<u8>> {
        let deadline = ctx.deadline;
        let cancel = ctx.cancellation.clone();
        // A cancelled worker can finish only a read. No cursor write, Process I/O or callback in it.
        tokio::task::spawn_blocking(move || {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            match self.read(invocation, limit) {
                Ok(result) => discovery::frame(&Reply {
                    v: wire::ABI,
                    id,
                    ok: true,
                    result: Some(result),
                    error: None,
                }),
                Err(Error::Denied(_)) => fault_frame(id, Fault::PermissionDenied),
                Err(Error::Limit(_)) => fault_frame(id, Fault::LimitExceeded),
                Err(_) => fault_frame(id, Fault::Unavailable),
            }
        })
        .await
        .map_err(|_| Error::Unavailable("Event page worker unavailable"))?
    }

    fn read(&self, invocation: Token, limit: u16) -> Result<Body> {
        let store = self
            .store
            .upgrade()
            .ok_or(Error::Unavailable("original Event page Store closed"))?;
        self.require_access(&store)?;
        let result = self.read_body(&store, invocation, limit);
        // In particular, do not release a row-count/size refusal under a later regrant.
        self.require_access(&store)?;
        self.reader.revalidate(&self.key)?;
        result
    }

    fn read_body(&self, store: &SessionStore, invocation: Token, limit: u16) -> Result<Body> {
        let page = store.events_read_typed_page(
            &self.reader,
            &self.key,
            &self.actor,
            &self.agent,
            EventReadAfter::Checkpoint(self.after.as_str().into()),
            limit.into(),
        )?;
        let EventReadOutcome::Page(page) = page else {
            return Err(Error::Unavailable("released Event page unavailable"));
        };
        let label =
            |s: &str| Token::new(s).map_err(|_| Error::Protocol("invalid Store Event label"));
        let events = page
            .events
            .into_iter()
            .map(|e| {
                Ok(TypedEventItem {
                    id: label(&e.id)?,
                    data: Body::new(e.data)
                        .map_err(|_| Error::Limit("Event data exceeds Process bound"))?,
                })
            })
            .collect::<Result<_>>()?;
        let result = EventsReadReply {
            invocation,
            event: self.definition.clone(),
            after: label(self.after.as_str())?,
            cursor: label(&page.next)?,
            events,
        };
        let value = serde_json::to_value(result)
            .map_err(|_| Error::Protocol("cannot encode Event page"))?;
        Body::new(value).map_err(|_| Error::Limit("Event page exceeds Process result bound"))
    }

    fn require_access(&self, store: &SessionStore) -> Result<()> {
        let current = store.authorize_agent_access_ref(
            &self.actor,
            self.agent.as_str(),
            SessionParticipationAction::View,
        )?;
        if current != self.access {
            return Err(Error::Denied("original Event page grant changed"));
        }
        Ok(())
    }
}

impl<'a> ProcessInvocation<'a> {
    pub fn with_event_page(self, page: ReleasedEventPage) -> ScopedProcessInvocation<'a> {
        ScopedProcessInvocation {
            caller: Some(page.actor.clone()),
            event_page: Some(Box::new(page)),
            ..self.into()
        }
    }
}

impl ScopedProcessInvocation<'_> {
    pub fn with_event_page(mut self, page: ReleasedEventPage) -> Result<Self> {
        if self.event_page.is_some() {
            return Err(Error::Conflict(
                "callback already has an Event page release",
            ));
        }
        self.bind_caller(&page.actor)?;
        self.event_page = Some(Box::new(page));
        Ok(self)
    }
}
