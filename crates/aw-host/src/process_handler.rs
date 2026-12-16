//! Host-driven delivery and suspension for one selected durable Handler executor.
use aw_agent_core::{Error, EventHandlerKey, ExtensionRegistry, Result};
use aw_extensions::ProcessHandler;
use aw_store::{
    EventHandlerAck, EventHandlerActivation, EventHandlerAuthority, EventHandlerExecutor,
    EventHandlerPoll, EventHandlerStart, SessionStore,
};
use std::sync::Arc;

pub struct ProcessHandlerBinding {
    handler: Arc<ProcessHandler>,
    target: Option<EventHandlerExecutor>,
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
        let reader = registry.event_handlers().reader()?;
        let handler = reader.get(key)?;
        if handler.retired()? {
            return Err(Error::Unavailable("selected EventHandler process retired"));
        }
        let (active, target) =
            store.events_handler_attach_executor(&reader, key, authority, start)?;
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

    // A liveness observation is not a lease through dispatch. Never hold
    // the Process connection while entering the Store.
    fn executor(&self) -> Result<&EventHandlerExecutor> {
        let executor = self
            .target
            .as_ref()
            .ok_or(Error::Unavailable("EventHandler attachment consumed"))?;
        if self.handler.retired()? {
            return Err(Error::Unavailable("selected EventHandler process retired"));
        }
        Ok(executor)
    }

    /// Poll as the service, not the Process. Release callback data separately.
    pub fn poll(&self, authority: &EventHandlerAuthority) -> Result<EventHandlerPoll> {
        self.executor()?.poll(authority)
    }

    /// A callback reply is not acceptance. ACK only the independently
    /// accepted receipt, without invoking the Process.
    pub fn ack(&self, authority: &EventHandlerAuthority, receipt: &str) -> Result<EventHandlerAck> {
        self.executor()?.ack(authority, receipt)
    }

    /// Explicitly stop durable delivery to this attachment, even if its Process is live.
    /// Does not ACK, cancel in-flight work or disable sibling definitions. `None` means
    /// this binding's one suspension attempt was already consumed.
    pub fn suspend(
        mut self,
        authority: &EventHandlerAuthority,
    ) -> Result<Option<EventHandlerActivation>> {
        self.suspend_target(authority)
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
        self.suspend_target(authority)
    }

    /// Run in the host's task scope alongside dispatch through the registered
    /// Handler. Cancelling this wait leaves the one-use target intact. Loss
    /// suspends only this activation; no ACK or automatic restart.
    pub async fn suspend_on_retirement(
        &mut self,
        authority: &EventHandlerAuthority,
    ) -> Result<Option<EventHandlerActivation>> {
        if self.target.is_none() {
            return Ok(None);
        }
        self.handler.wait_retired().await?;
        self.suspend_target(authority)
    }

    fn suspend_target(
        &mut self,
        authority: &EventHandlerAuthority,
    ) -> Result<Option<EventHandlerActivation>> {
        self.target
            .take()
            .map(|target| target.suspend(authority))
            .transpose()
    }
}
