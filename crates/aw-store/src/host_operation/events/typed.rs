//! A host-approved, keyed publication. No child-supplied source, data or identity.
use super::*;
use crate::{AgentLifecycle, WeakSessionStore};
use aw_agent_core::{CancellationToken, EventKey, EventTypeRegistry, EventTypeRegistryReader};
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
    generation: [u8; 32],
    revision: u64,
    head: String,
}

impl Source {
    fn current(tx: &Connection, actor: &PrincipalId, agent: &str) -> Result<Self> {
        let source = crate::agent_host::snapshot_in(tx, actor, agent)?;
        if !source.caller_permissions.control
            || source.lifecycle != AgentLifecycle::Open
            || source.active_turn.is_some()
        {
            return Err(Error::Denied(
                "host Event needs control of an idle open Agent",
            ));
        }
        Ok(Self {
            scope: StoreScope::load(tx)?,
            generation: source.access_generation,
            revision: source.rev,
            head: source.history_head,
        })
    }
}

/// Standalone host publication, not a model or delivery capability. The host
/// must authorize these exact public bytes for the source and chosen callback.
/// Preparation does not reserve the operation key or keep the Store open.
pub struct PreparedEventPublication {
    store: WeakSessionStore,
    caller: PrincipalId,
    subject: EventSubject,
    operation: OperationKey,
    source: Source,
    reader: EventTypeRegistryReader,
    key: EventKey<Value>,
    data: Value,
    input: TypedInput,
}

impl SessionStore {
    pub fn prepare_event_publication(
        &self,
        caller: &PrincipalId,
        agent: &AgentRef,
        operation: OperationKey,
        registry: &EventTypeRegistry,
        key: &EventKey<Value>,
        mut data: Value,
    ) -> Result<PreparedEventPublication> {
        let reader = registry.reader()?;
        reader.revalidate(key)?;
        let version = key
            .component_version()
            .ok_or(Error::Denied("host Event requires a pinned type"))?;
        let subject = EventSubject::from_resource_ref(agent.as_str(), key.event())
            .map_err(|_| Error::Denied("invalid host Event subject"))?;
        crate::event_authority::validate_data(&data)?;
        data.sort_all_objects();
        let bytes =
            serde_json::to_vec(&data).map_err(|_| Error::Protocol("invalid host Event data"))?;
        let input = TypedInput {
            revision: version.implementation_revision().to_owned(),
            data_digest: hash_parts(b"aw-event-data-v1", &[&bytes]),
        };
        let source = self.read_agent_snapshot(|tx| {
            if let Some((session, locator)) =
                origin_locator_in(tx, caller, agent.as_str(), operation.as_str())?
            {
                locator.authorize_conflict_in(tx, caller, &session)?;
                return Err(Error::Conflict(
                    "prior invocation; inspect the original operation",
                ));
            }
            Source::current(tx, caller, agent.as_str())
        })?;
        Ok(PreparedEventPublication {
            store: self.downgrade(),
            caller: caller.clone(),
            subject,
            operation,
            source,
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
            let call = PublicationCall {
                prepared: &self,
                deadline,
                cancel: &cancel,
                reply: &sender,
            };
            let result = call.publish();
            let _ = sender.send(result);
        });
        receiver.await.map_err(|_| {
            Error::Storage("Event publication worker lost; inspect original operation")
        })?
    }
}

#[derive(Clone, Copy)]
pub(super) struct PublicationCall<'a> {
    prepared: &'a PreparedEventPublication,
    deadline: Instant,
    cancel: &'a CancellationToken,
    reply: &'a oneshot::Sender<Result<String>>,
}

impl PublicationCall<'_> {
    fn check(&self) -> Result<()> {
        if self.reply.is_closed() || self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if Instant::now() >= self.deadline {
            return Err(Error::Timeout);
        }
        Ok(())
    }

    fn publish(self) -> Result<String> {
        self.check()?;
        let p = self.prepared;
        let store = p.store.upgrade().ok_or(Error::Unavailable(
            "original Event publication Store closed",
        ))?;
        let fact = store.apply_event_change(
            &p.caller,
            p.subject.source_ref(),
            p.operation.as_str(),
            Change::Typed(self),
        )?;
        if let Fact::Publish(publication) = fact {
            if let EventPublishOutcome::Published(event) = publication.outcome {
                return event
                    .id
                    .ok_or(Error::Storage("typed publication lost its Event ID"));
            }
        }
        Err(Error::Storage("invalid typed publication receipt"))
    }

    pub(super) fn authorize(&self, tx: &Connection) -> Result<()> {
        self.check()?;
        let p = self.prepared;
        p.reader.revalidate(&p.key)?;
        if Source::current(tx, &p.caller, p.subject.source_ref())? != p.source {
            return Err(Error::Denied("original Event publication source changed"));
        }
        Ok(())
    }

    pub(super) fn commit(self, tx: rusqlite::Transaction<'_>) -> Result<()> {
        let p = self.prepared;
        p.reader.try_while_registered(&p.key, || {
            self.check()?;
            db(tx.commit())
        })
    }

    pub(super) fn apply(self, tx: &Connection) -> Result<Fact> {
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

impl<'a> PublicationCall<'a> {
    pub(super) fn identity(&self) -> (HostOperationKind, &'a str, String) {
        let p = self.prepared;
        (
            HostOperationKind::EventsPublish,
            p.subject.source_ref(),
            p.input.fingerprint(&p.subject, &p.key.schema()),
        )
    }
}
