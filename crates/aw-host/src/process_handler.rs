//! Host-driven loss handling for one explicitly selected durable Handler executor.
use aw_agent_core::{Error, EventHandlerKey, ExtensionRegistry, Result};
use aw_extensions::ProcessHandler;
use aw_store::{
    EventHandlerActivation, EventHandlerAuthority, EventHandlerStart, EventHandlerSuspension,
    SessionStore,
};
use std::sync::Arc;

pub struct ProcessHandlerBinding {
    handler: Arc<ProcessHandler>,
    target: Option<EventHandlerSuspension>,
}

impl ProcessHandlerBinding {
    /// Explicit activation, not discovery. A compatible restart must have been
    /// suspended and freshly published in the owning registry. Never rebaseline.
    pub fn attach(
        store: &SessionStore,
        registry: &ExtensionRegistry,
        key: &EventHandlerKey<ProcessHandler>,
        authority: &EventHandlerAuthority,
        start: EventHandlerStart,
    ) -> Result<(EventHandlerActivation, Self)> {
        let handler = registry.snapshot()?.event_handler(key)?;
        if handler.retired()? {
            return Err(Error::Unavailable("selected EventHandler process retired"));
        }
        let (active, target) =
            store.events_handler_attach_executor(&key.descriptor(), authority, start)?;
        Ok((
            active,
            Self {
                handler,
                target: Some(target),
            },
        ))
    }

    /// No receipt or disclosure authority. Poll and release the input separately.
    pub fn handler(&self) -> &ProcessHandler {
        &self.handler
    }

    /// Drive after an invocation or on the host's liveness check. Busy and live
    /// do nothing. On confirmed retirement attempt exactly one fenced suspension;
    /// inspect the Store on failure rather than disabling a same-named successor.
    pub fn suspend_if_retired(
        &mut self,
        authority: &EventHandlerAuthority,
    ) -> Result<Option<EventHandlerActivation>> {
        if !self.handler.retired()? {
            return Ok(None);
        }
        self.target
            .take()
            .map(|target| target.suspend(authority))
            .transpose()
    }
}
