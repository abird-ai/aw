//! Owner approval for the original, journaled stock native write.
use aw_agent_core::{
    tool::{NativeWriteApproval, ToolBindingSnapshot},
    AgentExecutionBinding, Error, InvocationContext, JournalFuture, NativeToolWrite, Tool,
    ToolCall, ToolContext, ToolFuture, ToolSpec,
};
use serde_json::Value;
use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Decide one validated call against the configured filesystem root and current Tool grant.
/// Dropping the future ends its original continuation.
pub trait WriteApprovalResponder: Send + Sync {
    fn approve<'a>(
        &'a self,
        root: &'a Path,
        invocation: &'a InvocationContext,
        owner: &'a AgentExecutionBinding,
        call: &'a ToolCall,
        binding: &'a ToolBindingSnapshot,
    ) -> JournalFuture<'a, ()>;
}

tokio::task_local! {
    static RESPONDER: Arc<dyn WriteApprovalResponder>;
}

pub async fn with_responder<F: Future>(
    responder: Arc<dyn WriteApprovalResponder>,
    drive: F,
) -> F::Output {
    RESPONDER.scope(responder, drive).await
}

pub(crate) struct ReviewedWrite {
    pub(crate) tool: Arc<dyn Tool>,
    pub(crate) root: PathBuf,
    pub(crate) router: Arc<crate::operation_router::OperationRouterSlot>,
}

impl NativeWriteApproval for ReviewedWrite {
    fn approve<'a>(
        &'a self,
        invocation: &'a InvocationContext,
        owner: &'a AgentExecutionBinding,
        call: &'a ToolCall,
        binding: &'a ToolBindingSnapshot,
    ) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            self.router
                .require_reviewed_local_write(&binding.execution_site)?;
            let responder = RESPONDER
                .try_with(Arc::clone)
                .map_err(|_| Error::Denied("native Write approval responder unavailable"))?;
            responder
                .approve(&self.root, invocation, owner, call, binding)
                .await?;
            self.router
                .require_reviewed_local_write(&binding.execution_site)
        })
    }
}

impl Tool for ReviewedWrite {
    fn spec(&self) -> ToolSpec {
        self.tool.spec()
    }

    fn validate(&self, arguments: &Value) -> aw_agent_core::Result<()> {
        self.tool.validate(arguments)
    }

    fn native_write_approval(&self) -> Option<&dyn NativeWriteApproval> {
        Some(self)
    }

    fn execute_write<'a>(
        &'a self,
        write: NativeToolWrite<'a>,
        arguments: &'a Value,
    ) -> ToolFuture<'a> {
        Box::pin(async move {
            let context = write.into_approved_context(self, arguments)?;
            self.router
                .require_reviewed_local_write(&context.execution_site)?;
            context.check_cancellation()?;
            self.tool.execute(context, arguments).await
        })
    }

    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async {
            Err(Error::Denied(
                "native Write requires its original approved dispatch",
            ))
        })
    }
}
