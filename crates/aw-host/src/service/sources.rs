//! Capabilities supplied by a host that can drive the original source past registration.
use aw_agent_core::{PrincipalId, Result};
use aw_control::{
    sources::{SourceCondition, SourceJobRegistration},
    Method, OperationKey, TurnRef,
};

pub trait SourceRuntime: Send + Sync {
    fn available(&self, caller: &PrincipalId, origin: &str, method: Method) -> bool;
    fn register(
        &self,
        caller: &PrincipalId,
        origin: &str,
        key: &OperationKey,
        parent: &TurnRef,
        condition: &SourceCondition,
        wake: bool,
    ) -> Result<SourceJobRegistration>;
}
