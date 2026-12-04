//! Repeatable snapshots through the original Agent and Turn owners.
//!
//! Cursors validate a previously observed state; they are neither authority nor
//! consuming event-log positions. Watching never claims or cancels execution.

use super::{ScopedCall, Service};
use aw_agent_core::Result;
use aw_store::{ObservationOutcome, SessionStore};

/// Borrowed observation facet with no registry, task or retained cursor state.
#[derive(Clone, Copy)]
pub struct Observations<'a> {
    store: &'a SessionStore,
}

impl Service {
    #[inline]
    pub fn observations(&self) -> Observations<'_> {
        Observations { store: &self.store }
    }
}

impl Observations<'_> {
    /// Read the current canonical Agent or exact Turn snapshot.
    ///
    /// Omit `after` to establish a baseline. Reusing a cursor never consumes a
    /// change. Current origin, target and source disclosure gates run on every
    /// read; stale scope requires an explicitly requested fresh baseline.
    pub fn read<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        canonical_ref: &str,
        after: Option<&str>,
    ) -> Result<ObservationOutcome> {
        context.into().read(|context| {
            self.store.observation_read(
                context.caller,
                context.current_agent_ref,
                canonical_ref,
                after,
            )
        })
    }

    /// Wait at most 30 seconds for a different current snapshot.
    ///
    /// Local wake hints accelerate observation; a final durable read covers
    /// missed and external-process changes at the deadline. Intermediate states
    /// may coalesce. Dropping this future detaches only this observation, with no
    /// cursor advancement, execution cancellation or durable subscription.
    pub async fn watch<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        canonical_ref: &str,
        after: &str,
        wait_ms: u64,
    ) -> Result<ObservationOutcome> {
        let call = context.into();
        if wait_ms == 0 {
            return self.read(call, canonical_ref, Some(after));
        }
        call.watch(self.store.observation_watch(
            call.origin.caller,
            call.origin.current_agent_ref,
            canonical_ref,
            after,
            wait_ms,
        ))
        .await
    }
}
