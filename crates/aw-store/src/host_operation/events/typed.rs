//! A host-approved, keyed publication. No child-supplied source, data or identity.
use super::*;
use crate::{AgentLifecycle, WeakSessionStore};
use aw_agent_core::{
    CancellationToken, EventKey, EventPayload, EventTypeRegistry, EventTypeRegistryReader,
};
use aw_control::{AgentRef, OperationKey};
use serde_json::Value;
use tokio::{sync::oneshot, time::Instant};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TypedInput {
    revision: String,
    data_digest: String,
}

impl TypedInput {
    pub(super) fn fingerprint(
        &self,
        subject: &EventSubject,
        schema: &aw_agent_core::EventSchemaRef,
    ) -> String {
        hash_parts(
            b"aw-typed-host-event-v1",
            &[
                subject.as_str().as_bytes(),
                schema.extension.as_bytes(),
                schema.id.as_bytes(),
                &schema.version.to_be_bytes(),
                self.revision.as_bytes(),
                self.data_digest.as_bytes(),
            ],
        )
    }
}

#[derive(PartialEq, Eq)]
struct Source {
    scope: StoreScope,
    writer_epoch: u64,
    generation: [u8; 32],
    revision: u64,
    head: String,
}

impl Source {
    fn current(
        tx: &Connection,
        actor: &PrincipalId,
        origin: crate::AgentStateOrigin<'_>,
    ) -> Result<Self> {
        let agent = origin.reference;
        let source = crate::agent_host::snapshot_in(tx, actor, agent)?;
        if !source.caller_permissions.control
            || source.lifecycle != AgentLifecycle::Open
            || source.active_turn.is_some()
        {
            return Err(Error::Denied(
                "host Event needs control of an idle open Agent",
            ));
        }
        let (session, _) = agent_owner::key_for_ref(tx, agent)?;
        let writer = crate::workspace_writer::require_workspace_writer_for_session(tx, &session)?;
        if let Some(epoch) = origin.writer_epoch {
            writer.require_epoch(epoch)?;
        }
        Ok(Self {
            scope: StoreScope::load(tx)?,
            writer_epoch: writer.writer_epoch,
            generation: source.access_generation,
            revision: source.rev,
            head: source.history_head,
        })
    }
}

enum Payload<'a, T> {
    Process(Value),
    Native(&'a T, Window<'a>),
}

// A retained invocation observed before native encoding may only be read,
// never converted into a new effect if the Store is restored under the codec.
enum Selection {
    Fresh(Source),
    Prior(StoreScope),
}

/// Standalone host publication, not a model or delivery capability. The host
/// must authorize these exact public bytes for the source and chosen callback.
/// Preparation does not reserve the operation key or keep the Store open.
pub struct PreparedEventPublication<T = Value> {
    store: WeakSessionStore,
    caller: PrincipalId,
    subject: EventSubject,
    operation: OperationKey,
    selection: Selection,
    reader: EventTypeRegistryReader,
    key: EventKey<T>,
    data: Value,
    input: TypedInput,
}

impl SessionStore {
    pub fn prepare_event_publication<'a>(
        &self,
        caller: &PrincipalId,
        agent: impl Into<crate::AgentStateOrigin<'a>>,
        operation: OperationKey,
        registry: &EventTypeRegistry,
        key: &EventKey<Value>,
        data: Value,
    ) -> Result<PreparedEventPublication> {
        self.prepare_keyed_event(
            caller,
            agent.into(),
            operation,
            registry,
            key,
            Payload::Process(data),
        )
    }

    /// Publish approved public metadata as the authenticated origin. Returns
    /// (original Event ID, newly committed); only a new commit needs a wake.
    #[allow(clippy::too_many_arguments)]
    pub fn host_events_publish_typed<'a, T: EventPayload>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        operation: &OperationKey,
        registry: &EventTypeRegistry,
        key: &EventKey<T>,
        value: &T,
        deadline: Option<Instant>,
        cancel: Option<&CancellationToken>,
    ) -> Result<(String, bool)> {
        let window = Window {
            deadline,
            cancel,
            reply: None,
        };
        window.check()?;
        let prepared = self.prepare_keyed_event(
            caller,
            origin.into(),
            operation.clone(),
            registry,
            key,
            Payload::Native(value, window),
        )?;
        Call {
            prepared: &prepared,
            window,
        }
        .publish()
    }

    fn prepare_keyed_event<T: EventPayload>(
        &self,
        caller: &PrincipalId,
        agent: crate::AgentStateOrigin<'_>,
        operation: OperationKey,
        registry: &EventTypeRegistry,
        key: &EventKey<T>,
        payload: Payload<'_, T>,
    ) -> Result<PreparedEventPublication<T>> {
        let selection = self.read_agent_snapshot(|tx| {
            if let Some((session, locator)) =
                origin_locator_in(tx, caller, agent.reference, operation.as_str())?
            {
                locator.authorize_conflict_in(tx, caller, &session)?;
                if matches!(payload, Payload::Process(_))
                    || locator.kind != HostOperationKind::EventsPublish
                    || locator.target_session != session
                    || locator.target_branch != locator.origin_branch
                {
                    return Err(Error::Conflict(
                        "prior invocation; inspect the original operation",
                    ));
                }
                // Require disclosure before running a native codec on a retry.
                if !matches!(read_in(tx, caller, &session, &locator, None)?,
                    Fact::Publish(p) if p.typed.is_some())
                {
                    return Err(Error::Conflict("operation is not typed Event publication"));
                }
                return Ok(Selection::Prior(StoreScope::load(tx)?));
            }
            Source::current(tx, caller, agent).map(Selection::Fresh)
        })?;
        let reader = registry.reader()?;
        reader.revalidate(key)?;
        let version = key
            .component_version()
            .ok_or(Error::Denied("host Event requires a pinned type"))?;
        let subject = EventSubject::from_resource_ref(agent.reference, key.event())
            .map_err(|_| Error::Denied("invalid host Event subject"))?;
        // Source selected before application code; no Store or registry lock held.
        let mut data = match payload {
            Payload::Process(data) => {
                crate::event_authority::validate_data(&data)?;
                data
            }
            Payload::Native(value, window) => {
                window.check()?;
                crate::event_publish::encode_typed(value)?
            }
        };
        data.sort_all_objects();
        let bytes =
            serde_json::to_vec(&data).map_err(|_| Error::Protocol("invalid host Event data"))?;
        let input = TypedInput {
            revision: version.implementation_revision().to_owned(),
            data_digest: hash_parts(b"aw-event-data-v1", &[&bytes]),
        };
        Ok(PreparedEventPublication {
            store: self.downgrade(),
            caller: caller.clone(),
            subject,
            operation,
            selection,
            reader,
            key: key.clone(),
            data,
            input,
        })
    }

    /// Inspect the original ID without a live codec or re-executing a callback.
    /// None is not proof of non-execution: older receipts lack this field.
    pub fn host_published_event_id(
        &self,
        caller: &PrincipalId,
        origin: &AgentRef,
        operation: &OperationKey,
    ) -> Result<Option<String>> {
        self.read_agent_snapshot(|tx| {
            let Some((session, locator)) =
                origin_locator_in(tx, caller, origin.as_str(), operation.as_str())?
            else {
                return Ok(None);
            };
            if locator.kind != HostOperationKind::EventsPublish {
                locator.authorize_conflict_in(tx, caller, &session)?;
                return Err(Error::Conflict("operation is not Event publication"));
            }
            let Fact::Publish(p) = read_in(tx, caller, &session, &locator, None)? else {
                return Err(Error::Storage("invalid Event publication receipt"));
            };
            Ok(match p.outcome {
                EventPublishOutcome::Published(event) => event.id,
                EventPublishOutcome::CausalExhausted { .. } => None,
            })
        })
    }
}

impl PreparedEventPublication {
    pub fn event(&self) -> &EventKey<Value> {
        &self.key
    }
    pub fn data(&self) -> &Value {
        &self.data
    }

    /// A dropped wait can race commit. Inspect the same operation key.
    pub async fn publish(self, deadline: Instant, cancel: &CancellationToken) -> Result<String> {
        let cancel = cancel.clone();
        let (sender, receiver) = oneshot::channel();
        tokio::task::spawn_blocking(move || {
            let call = Call {
                prepared: &self,
                window: Window {
                    deadline: Some(deadline),
                    cancel: Some(&cancel),
                    reply: Some(&sender),
                },
            };
            let result = call.publish().map(|(id, _)| id);
            let _ = sender.send(result);
        });
        receiver.await.map_err(|_| {
            Error::Storage("Event publication worker lost; inspect original operation")
        })?
    }
}

#[derive(Clone, Copy)]
struct Window<'a> {
    deadline: Option<Instant>,
    cancel: Option<&'a CancellationToken>,
    reply: Option<&'a oneshot::Sender<Result<String>>>,
}

impl Window<'_> {
    fn check(self) -> Result<()> {
        if self.reply.is_some_and(oneshot::Sender::is_closed)
            || self.cancel.is_some_and(CancellationToken::is_cancelled)
        {
            return Err(Error::Cancelled);
        }
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err(Error::Timeout);
        }
        Ok(())
    }
}

// Keep the exact Rust key through commit, without specializing the entire
// Event transaction for every payload type.
pub(super) trait PublicationCall {
    fn identity(&self) -> (HostOperationKind, &str, String);
    fn authorize(&self, tx: &Connection, replay: bool) -> Result<()>;
    fn apply(&self, tx: &Connection) -> Result<Fact>;
    fn commit(&self, tx: rusqlite::Transaction<'_>) -> Result<()>;
}

struct Call<'a, T> {
    prepared: &'a PreparedEventPublication<T>,
    window: Window<'a>,
}

impl<T: EventPayload> Call<'_, T> {
    fn publish(&self) -> Result<(String, bool)> {
        self.window.check()?;
        let p = self.prepared;
        let store = p.store.upgrade().ok_or(Error::Unavailable(
            "original Event publication Store closed",
        ))?;
        let (fact, fresh) = store.apply_event_change(
            &p.caller,
            p.subject.source_ref().into(),
            p.operation.as_str(),
            Change::Typed(self),
        )?;
        if let Fact::Publish(publication) = fact {
            if let EventPublishOutcome::Published(event) = publication.outcome {
                let id = event
                    .id
                    .ok_or(Error::Storage("typed publication lost its Event ID"))?;
                return Ok((id, fresh));
            }
        }
        Err(Error::Storage("invalid typed publication receipt"))
    }
}

impl<T: EventPayload> PublicationCall for Call<'_, T> {
    fn identity(&self) -> (HostOperationKind, &str, String) {
        let p = self.prepared;
        (
            HostOperationKind::EventsPublish,
            p.subject.source_ref(),
            p.input.fingerprint(&p.subject, &p.key.schema()),
        )
    }

    fn authorize(&self, tx: &Connection, replay: bool) -> Result<()> {
        self.window.check()?;
        let p = self.prepared;
        p.reader.revalidate(&p.key)?;
        let current = match &p.selection {
            Selection::Fresh(source) => {
                Source::current(tx, &p.caller, p.subject.source_ref().into())? == *source
            }
            Selection::Prior(scope) => replay && StoreScope::load(tx)? == *scope,
        };
        if !current {
            return Err(Error::Denied("original Event publication source changed"));
        }
        Ok(())
    }

    fn commit(&self, tx: rusqlite::Transaction<'_>) -> Result<()> {
        let p = self.prepared;
        p.reader.try_while_registered(&p.key, || {
            self.window.check()?;
            db(tx.commit())
        })
    }

    fn apply(&self, tx: &Connection) -> Result<Fact> {
        let p = self.prepared;
        let (outcome, manifest) = SessionStore::publish_host_event_in(
            tx,
            &p.caller,
            p.subject.source_ref(),
            p.key.event(),
            Some(&p.data),
            Some(&p.key.schema()),
        )?;
        let publication = Publication {
            subject: p.subject.clone(),
            turn: None,
            outcome,
            manifest,
            typed: Some(p.input.clone()),
        };
        Ok(Fact::Publish(Box::new(publication)))
    }
}
