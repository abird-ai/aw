//! Durable Event delivery and replayable reads through the original Store.
use super::{CallContext, ScopedCall, Service};
use aw_agent_core::{
    Error, EventKey, EventPayload, EventTypeRegistry, EventTypeRegistryReader, Result,
};
use aw_control::{events::*, AgentRef, Disposition, OperationKey, OperationReceipt, OperationRef};
pub use aw_store::{
    EventReadAfter, EventReadOutcome, EventReadPage, EventSubscriptionState, EventSubscriptionView,
    TypedEvent,
};
use aw_store::{SessionStore, TypedEventCaller};

/// Host-owned automatic delivery. Durable publications and subscriptions
/// remain usable by an explicitly driven scheduler when this is absent.
pub trait EventRuntime: Send + Sync {
    /// Select without installing a grant. The Store commits the selection with the rule.
    fn select_subscription_wake(
        &self,
        _store: &SessionStore,
        _caller: &aw_agent_core::PrincipalId,
        _recipient: &str,
    ) -> Result<Option<aw_store::EventWakeSelection>> {
        Ok(None)
    }
    fn published(&self);
    /// Release protected file Event detail only while the current native grant is held.
    fn with_file_event_binding(
        &self,
        _caller: &aw_agent_core::PrincipalId,
        _origin: &str,
        _read: &mut dyn FnMut(&[u8; 32]) -> Result<()>,
    ) -> Result<bool> {
        Ok(false)
    }
}

#[derive(Clone, Copy)]
pub struct Events<'a> {
    store: &'a SessionStore,
    runtime: Option<&'a dyn EventRuntime>,
}
impl Service {
    pub fn events(&self) -> Events<'_> {
        self.events_with_runtime(None)
    }

    pub fn events_with_runtime<'a>(&'a self, runtime: Option<&'a dyn EventRuntime>) -> Events<'a> {
        Events {
            store: &self.store,
            runtime,
        }
    }
}

impl CallContext<'_> {
    pub(super) fn event_origin(&self) -> Result<AgentRef> {
        AgentRef::new(self.current_agent_ref)
            .map_err(|_| Error::Protocol("invalid Event operation origin"))
    }
}

impl Events<'_> {
    /// Each page is read from the caller’s immutable checkpoint under current authority.
    pub async fn read<'a>(
        &self,
        call: impl Into<ScopedCall<'a>>,
        req: &ReadEventsRequest,
    ) -> Result<EventReadResult> {
        req.validate()
            .map_err(|_| Error::Denied("invalid Event read request"))?;
        let mut bounded = req.clone();
        bounded
            .limit_for_budget(aw_control::MAX_RESPONSE_BYTES)
            .map_err(|_| Error::Limit("Event page cannot fit the response"))?;
        let call = call.into();
        let after = match &req.after {
            ReadAfter::Now => EventReadAfter::Now,
            ReadAfter::Earliest => EventReadAfter::Earliest,
            ReadAfter::Checkpoint(checkpoint) => {
                EventReadAfter::Checkpoint(checkpoint.as_str().to_owned())
            }
        };
        let outcome = call
            .watch(self.store.host_events_read(
                call.origin.caller,
                call.origin.current_agent_ref,
                req.subject.as_str(),
                after,
                usize::from(bounded.limit),
                u64::from(req.wait_ms),
            ))
            .await?;
        let mut value = match outcome {
            EventReadOutcome::Page(page) => EventReadResult::Page {
                next: EventCheckpoint::try_from(page.next)
                    .map_err(|_| Error::Storage("invalid stored Event checkpoint"))?,
                events: page
                    .events
                    .into_iter()
                    .map(|event| {
                        Ok(EventFact {
                            id: event.id,
                            subject: EventSubject::parse(&event.subject)
                                .map_err(|_| Error::Storage("invalid stored Event subject"))?,
                            event_rev: event.event_rev.into(),
                            data: None,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?,
            },
            EventReadOutcome::AuthorizationUnavailable => {
                EventReadResult::AuthorizationUnavailable {}
            }
            EventReadOutcome::CheckpointStale => EventReadResult::CheckpointStale {},
            EventReadOutcome::CheckpointExpired => EventReadResult::CheckpointExpired {},
        };
        self.project_file_changes(call.origin, &req.subject, &mut value)?;
        call.check()?;
        value
            .validate_for(req)
            .map_err(|_| Error::Storage("invalid Event page from original owner"))?;
        Ok(value)
    }

    /// One authorized page for an exact Agent and registered Event schema.
    /// The caller supplies a live reader and key, not a wire subject or a grant.
    pub fn read_typed_page<'a, T: EventPayload>(
        &self,
        call: impl Into<ScopedCall<'a>>,
        registry: &EventTypeRegistryReader,
        key: &EventKey<T>,
        agent: &AgentRef,
        after: EventReadAfter,
        limit: usize,
    ) -> Result<EventReadOutcome<TypedEvent<T>>> {
        let call = call.into();
        call.read(|origin| {
            self.store.events_read_typed_page(
                registry,
                key,
                TypedEventCaller::bound(origin.caller, origin.current_agent_ref, &|| call.check())?,
                agent,
                after,
                limit,
            )
        })
    }

    /// Same checkpoint as `read_typed_page`. Charge once for the whole wait;
    /// the Store reauthorizes the origin on every read through the final timeout.
    #[allow(clippy::too_many_arguments)]
    pub async fn read_typed<'a, T: EventPayload>(
        &self,
        call: impl Into<ScopedCall<'a>>,
        registry: &mut EventTypeRegistryReader,
        key: &EventKey<T>,
        agent: &AgentRef,
        after: EventReadAfter,
        limit: usize,
        wait_ms: u64,
    ) -> Result<EventReadOutcome<TypedEvent<T>>> {
        let call = call.into();
        let origin = call.origin;
        call.watch(self.store.events_read_typed(
            registry,
            key,
            TypedEventCaller::bound(origin.caller, origin.current_agent_ref, &|| call.check())?,
            agent,
            after,
            limit,
            wait_ms,
        ))
        .await
    }

    fn project_file_changes(
        &self,
        ctx: CallContext<'_>,
        selector: &EventPattern,
        page: &mut EventReadResult,
    ) -> Result<()> {
        let EventReadResult::Page { events, .. } = page else {
            return Ok(());
        };
        let file_change = |fact: &EventFact| fact.subject.file_change_source().is_some();
        if !events.iter().any(file_change) {
            return Ok(());
        }
        if let Some(runtime) = self.runtime {
            let mut release = |binding: &[u8; 32]| {
                self.store.project_file_change_details(
                    ctx.caller,
                    ctx.current_agent_ref,
                    binding,
                    events,
                )
            };
            match runtime.with_file_event_binding(ctx.caller, ctx.current_agent_ref, &mut release) {
                Ok(true) => {}
                Ok(false) | Err(Error::Denied(_)) => {
                    for event in events.iter_mut().filter(|event| file_change(event)) {
                        event.data = None;
                    }
                }
                Err(error) => return Err(error),
            }
        }
        // A reader following a file stream needs complete detail or the same
        // checkpoint for a retry. A wildcard reader may receive a visible marker.
        if events.iter().any(|event| {
            file_change(event)
                && event.subject.as_str() == selector.as_str()
                && event.data.is_none()
        }) {
            *page = EventReadResult::AuthorizationUnavailable {};
        }
        Ok(())
    }

    /// List active or lagged rules. Resume after the last returned subject.
    /// Requires origin View and recipient Control or Manage, not a live writer.
    pub fn list_subscriptions<'a>(
        &self,
        call: impl Into<ScopedCall<'a>>,
        recipient: &AgentRef,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<EventSubscriptionView>> {
        call.into().read(|origin| {
            self.store.events_subscriptions_list(
                origin.metadata_caller(),
                recipient.as_str(),
                after,
                limit,
            )
        })
    }

    pub fn subscribe<'a>(
        &self,
        call: impl Into<ScopedCall<'a>>,
        key: &OperationKey,
        req: &SubscribeEventsRequest,
    ) -> Result<OperationReceipt<SubscriptionUpdate>> {
        let call = call.into().enter()?;
        let origin = call.origin;
        let value = match (req.enabled, self.runtime) {
            (true, Some(runtime)) => self.store.host_events_subscribe_routed(
                origin.caller,
                origin.state_origin(),
                key.as_str(),
                req,
                || {
                    call.check()?;
                    let wake = runtime.select_subscription_wake(
                        self.store,
                        origin.caller,
                        req.recipient_ref.as_str(),
                    )?;
                    call.check()?;
                    Ok(wake)
                },
            )?,
            _ => self.store.host_events_subscribe(
                origin.caller,
                origin.state_origin(),
                key.as_str(),
                req,
            )?,
        };
        Ok(receipt(origin.event_origin()?, key, value))
    }

    pub(super) fn subscribe_directory_watch<'a>(
        &self,
        call: ScopedCall<'a>,
        key: &OperationKey,
        req: &SubscribeEventsRequest,
    ) -> Result<OperationReceipt<SubscriptionUpdate>> {
        let origin = call.enter()?.origin;
        let runtime = self
            .runtime
            .ok_or(Error::Denied("native file grant unavailable"))?;
        let mut update = None;
        runtime.with_file_event_binding(
            origin.caller,
            origin.current_agent_ref,
            &mut |binding| {
                update = Some(self.store.subscribe_directory_watch(
                    origin.caller,
                    origin.state_origin(),
                    key.as_str(),
                    req,
                    binding,
                )?);
                Ok(())
            },
        )?;
        Ok(receipt(
            origin.event_origin()?,
            key,
            update.ok_or(Error::Denied("original watch unavailable"))?,
        ))
    }

    /// Publish standalone public metadata approved for this exact Agent.
    /// Not a Turn, Handler or Process port. A replay returns the original ID
    /// without notifying subscribers again. Use [`super::Operations::published_event_id`]
    /// after reply loss or registration withdrawal.
    pub fn publish_typed<'a, T: EventPayload>(
        &self,
        call: impl Into<ScopedCall<'a>>,
        operation: &OperationKey,
        registry: &EventTypeRegistry,
        key: &EventKey<T>,
        data: &T,
    ) -> Result<OperationReceipt<String>> {
        let call = call.into().enter()?;
        let origin = call.origin;
        let agent = origin.event_origin()?;
        let (id, fresh) = self.store.host_events_publish_typed(
            origin.caller,
            origin.state_origin(),
            operation,
            registry,
            key,
            data,
            call.deadline(),
            call.cancellation(),
        )?;
        if let (true, Some(runtime)) = (fresh, self.runtime) {
            runtime.published();
        }
        Ok(receipt(agent, operation, id))
    }

    pub fn publish<'a>(
        &self,
        call: impl Into<ScopedCall<'a>>,
        key: &OperationKey,
        req: &PublishEventRequest,
    ) -> Result<OperationReceipt<EventPublication>> {
        req.validate()
            .map_err(|_| Error::Denied("invalid custom Event publication"))?;
        let origin = call.into().enter()?.origin;
        let (value, fresh) = self.store.host_events_publish_with_status(
            origin.caller,
            origin.state_origin(),
            key.as_str(),
            req,
        )?;
        if let (true, Some(runtime)) = (fresh, self.runtime) {
            runtime.published();
        }
        Ok(receipt(origin.event_origin()?, key, value))
    }
}

fn receipt<T>(origin_agent_ref: AgentRef, key: &OperationKey, value: T) -> OperationReceipt<T> {
    OperationReceipt {
        operation_ref: OperationRef {
            origin_agent_ref,
            operation_key: key.clone(),
        },
        disposition: Disposition::Applied,
        value: Some(value),
        execution_ref: None,
        observation: None,
    }
}
