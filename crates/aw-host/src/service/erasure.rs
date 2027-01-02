//! Host admission for the backend-independent maintenance protocol.
use super::{CallContext, ScopedCall};
use aw_agent_core::Result;
pub use aw_store_api::erasure::*;

fn scope(context: CallContext<'_>) -> Maintenance<'_> {
    Maintenance {
        principal: context.caller,
        agent: context.current_agent_ref,
        project: context.current_project_ref,
        state_writer_epoch: context.state_writer_epoch,
    }
}

impl ErasureRequest for &CallContext<'_> {
    fn admit(&self) -> Result<Maintenance<'_>> {
        Ok(scope(**self))
    }
    fn check(&self) -> Result<()> {
        Ok(())
    }
}

impl ErasureRequest for ScopedCall<'_> {
    fn admit(&self) -> Result<Maintenance<'_>> {
        Ok(scope(self.enter()?.origin))
    }
    fn check(&self) -> Result<()> {
        ScopedCall::check(self)
    }
}

impl ErasureRequest for &ScopedCall<'_> {
    fn admit(&self) -> Result<Maintenance<'_>> {
        (**self).admit()
    }
    fn check(&self) -> Result<()> {
        ScopedCall::check(self)
    }
}
