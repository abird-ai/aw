//! Read-only observation of original host operation custody.

use super::{ScopedCall, Service};
use aw_agent_core::{extension_registry::authoring::DefinitionName, Result};
use aw_control::OperationKey;
use aw_store::{ActorQueueView, HostOperationReceipt, SessionStore};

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
    /// Verify a current-Agent Send against the host's saved Action name,
    /// component version and exact submission. No registration or dispatch.
    /// A mismatch conflicts; absence does not imply it is safe to resubmit.
    pub fn action_send<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        key: &OperationKey,
        text: &str,
        expected_rev: Option<u64>,
        action: &DefinitionName,
    ) -> Result<Option<ActorQueueView>> {
        context.into().read(|origin| {
            self.store.action_send_receipt(
                origin.caller,
                origin.current_agent_ref,
                key,
                text,
                expected_rev,
                action,
            )
        })
    }

    /// Original publication ID in this caller/origin namespace, not proof
    /// of a particular schema, payload or callback. No registry required.
    /// A missing ID does not rule out a concurrent or historical commit.
    pub fn published_event_id<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation: &OperationKey,
    ) -> Result<Option<String>> {
        context.into().read(|origin| {
            self.store
                .host_published_event_id(origin.caller, &origin.event_origin()?, operation)
        })
    }

    /// Find an original operation by key in the trusted caller/origin scope.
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
