//! Read-only observation of original host operation custody.

use super::{ScopedCall, Service};
use aw_agent_core::Result;
use aw_store::{HostOperationReceipt, SessionStore};

/// Borrowed original-operation lookup. No live runtime capability is required.
#[derive(Clone, Copy)]
pub struct Operations<'a> {
    store: &'a SessionStore,
}

impl Service {
    /// Observe original custody without allocating or starting runtime work.
    #[inline]
    pub fn operations(&self) -> Operations<'_> {
        Operations { store: &self.store }
    }
}

impl Operations<'_> {
    /// Find an original create/send/cancel by key in the trusted caller/origin scope.
    ///
    /// The original Store checks current origin and any published target View
    /// in the same read snapshot as the receipt. It returns original creation,
    /// Queue or Control custody, including unresolved states, without replay.
    /// A creation receipt has no target until the Agent is published.
    ///
    /// None means no locator was retained at the read instant. It is not proof
    /// that a concurrent attempt cannot be accepted, or permission to issue a
    /// replacement key. Missing/damaged custody behind a locator is an error.
    pub fn get<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
    ) -> Result<Option<HostOperationReceipt>> {
        context.into().read(|context| {
            self.store
                .host_operation_get(context.caller, context.current_agent_ref, operation_key)
        })
    }
}
