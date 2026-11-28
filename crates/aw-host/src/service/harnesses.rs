//! Durable candidate metadata through the original Store and operation custody.
//! Persistence does not resolve code, grant authority or activate an Agent.

use super::{CallContext, Service};
use aw_agent_core::Result;
use aw_control::{HarnessDefinition, HarnessDiff, HarnessPrepareReceipt, HarnessRevision};
use aw_store::SessionStore;

#[derive(Clone, Copy)]
pub struct Harnesses<'a> {
    store: &'a SessionStore,
}

impl Service {
    #[inline]
    pub fn harnesses(&self) -> Harnesses<'_> {
        Harnesses { store: &self.store }
    }
}

impl Harnesses<'_> {
    /// Encrypted candidate custody requires the existing persistent Store.
    pub fn is_available(&self) -> bool {
        self.store.directory().is_some()
    }

    pub fn prepare(
        &self,
        context: &CallContext<'_>,
        operation_key: &str,
        definition: HarnessDefinition,
    ) -> Result<HarnessPrepareReceipt> {
        self.store.host_harness_prepare(
            context.caller,
            context.current_agent_ref,
            operation_key,
            definition,
        )
    }

    pub fn get(&self, context: &CallContext<'_>, revision: &str) -> Result<HarnessRevision> {
        self.store
            .host_harness_get(context.caller, context.current_agent_ref, revision)
    }

    /// Return a local authoring value; no persistent draft is created.
    pub fn fork(
        &self,
        context: &CallContext<'_>,
        revision: &str,
        proposed_name: Option<&str>,
    ) -> Result<HarnessDefinition> {
        self.store.host_harness_fork(
            context.caller,
            context.current_agent_ref,
            revision,
            proposed_name,
        )
    }

    pub fn diff(
        &self,
        context: &CallContext<'_>,
        before: &str,
        after: &str,
    ) -> Result<HarnessDiff> {
        self.store
            .host_harness_diff(context.caller, context.current_agent_ref, before, after)
    }
}
