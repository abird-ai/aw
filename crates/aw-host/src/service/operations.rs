//! Read-only observation of original host operation custody.

use super::{CallContext, Service};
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
    /// Find an original send/cancel by key in the trusted caller/origin scope.
    ///
    /// The original Store checks current origin and target View permissions in
    /// the same read snapshot as the receipt. It returns current Queue/Control
    /// custody, including unresolved controls, without replaying an operation.
    ///
    /// None means no locator was retained at the read instant. It is not proof
    /// that a concurrent attempt cannot be accepted, or permission to issue a
    /// replacement key. Missing/damaged custody behind a locator is an error.
    pub fn get(
        &self,
        context: &CallContext<'_>,
        operation_key: &str,
    ) -> Result<Option<HostOperationReceipt>> {
        self.store
            .host_operation_get(context.caller, context.current_agent_ref, operation_key)
    }
}
