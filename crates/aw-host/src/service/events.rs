//! Durable Event delivery and replayable reads through the original Store.
use super::{CallContext, ScopedCall, Service};
use aw_agent_core::{Error, Result};
use aw_control::{events::*, AgentRef, Disposition, OperationKey, OperationReceipt, OperationRef};
use aw_store::{EventReadAfter, EventReadOutcome, SessionStore};

/// Host-owned automatic delivery. Durable publications and subscriptions
/// remain usable by an explicitly driven scheduler when this is absent.
pub trait EventRuntime: Send + Sync {
    fn subscription_wake(
        &self,
        caller: &aw_agent_core::PrincipalId,
        recipient: &str,
    ) -> Result<Option<String>>;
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

    pub fn subscribe<'a>(
        &self,
        call: impl Into<ScopedCall<'a>>,
        key: &OperationKey,
        req: &SubscribeEventsRequest,
    ) -> Result<OperationReceipt<SubscriptionUpdate>> {
        let origin = call.into().enter()?.origin;
        let wake = if let (true, Some(runtime)) = (req.enabled, self.runtime) {
            runtime.subscription_wake(origin.caller, req.recipient_ref.as_str())?
        } else {
            None
        };
        let value = self.store.host_events_subscribe_with_wake(
            origin.caller,
            origin.current_agent_ref,
            key.as_str(),
            req,
            wake.as_deref(),
        )?;
        receipt(origin.current_agent_ref, key, value)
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
                    origin.current_agent_ref,
                    key.as_str(),
                    req,
                    binding,
                )?);
                Ok(())
            },
        )?;
        receipt(
            origin.current_agent_ref,
            key,
            update.ok_or(Error::Denied("original watch unavailable"))?,
        )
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
        let value = self.store.host_events_publish(
            origin.caller,
            origin.current_agent_ref,
            key.as_str(),
            req,
        )?;
        if let Some(runtime) = self.runtime {
            runtime.published();
        }
        receipt(origin.current_agent_ref, key, value)
    }
}

fn receipt<T>(origin: &str, key: &OperationKey, value: T) -> Result<OperationReceipt<T>> {
    Ok(OperationReceipt {
        operation_ref: OperationRef {
            origin_agent_ref: AgentRef::new(origin)
                .map_err(|_| Error::Protocol("invalid Event operation origin"))?,
            operation_key: key.clone(),
        },
        disposition: Disposition::Applied,
        value: Some(value),
        execution_ref: None,
        observation: None,
    })
}
