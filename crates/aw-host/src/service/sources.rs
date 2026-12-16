//! Capabilities supplied by a host that can drive the original source past registration.
use aw_agent_core::{PrincipalId, Result};
use aw_control::{
    sources::{SourceCondition, SourceJobRegistration},
    Method, OperationKey, TurnRef,
};

/// Mutations must use the supplied Store and the original driver's writer,
/// matching any trusted Actor epoch in the context before handoff.
pub trait SourceRuntime: Send + Sync {
    fn available(&self, caller: &PrincipalId, origin: &str, method: Method) -> bool;
    /// Cancel an issued alarm through its original clock registration.
    fn cancel_alarm(
        &self,
        _store: &aw_store::SessionStore,
        _context: super::CallContext<'_>,
        _key: &OperationKey,
        _job: &aw_control::SourceJobRef,
        _revision: Option<u64>,
    ) -> Result<aw_control::CancelReceipt> {
        Err(aw_agent_core::Error::Denied("no native clock owner"))
    }

    /// Cancel the caller's exact standing directory watch under the driver's live file grant.
    fn cancel_file_change(
        &self,
        _store: &aw_store::SessionStore,
        _context: super::CallContext<'_>,
        _key: &OperationKey,
        _job: &aw_control::SourceJobRef,
        _revision: Option<u64>,
    ) -> Result<aw_control::CancelReceipt> {
        Err(aw_agent_core::Error::Denied(
            "no native directory watch owner",
        ))
    }

    fn register(
        &self,
        store: &aw_store::SessionStore,
        context: super::CallContext<'_>,
        key: &OperationKey,
        parent: &TurnRef,
        condition: &SourceCondition,
        wake: bool,
    ) -> Result<SourceJobRegistration>;
}
