//! Owner approval for an original journaled native call.
use aw_agent_core::{
    tool::{NativeToolApproval, ToolBindingSnapshot},
    AgentExecutionBinding, Error, InvocationContext, JournalFuture, NativeToolCall, Tool, ToolCall,
    ToolContext, ToolFuture, ToolSpec,
};
use serde_json::Value;
use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Copy, Debug)]
pub struct ShellApprovalContext {
    pub runtime_binding: [u8; 32],
    pub sandboxed: bool,
}

/// Decide one validated call under its current Tool grant. Dropping the
/// future ends the original continuation.
pub trait ToolApprovalResponder: Send + Sync {
    fn approve_tool<'a>(
        &'a self,
        root: &'a Path,
        invocation: &'a InvocationContext,
        owner: &'a AgentExecutionBinding,
        call: &'a ToolCall,
        binding: &'a ToolBindingSnapshot,
        shell: Option<ShellApprovalContext>,
    ) -> JournalFuture<'a, ()> {
        if shell.is_some() {
            return Box::pin(async { Err(Error::Denied("Bash approval responder unavailable")) });
        }
        self.approve(root, invocation, owner, call, binding)
    }

    /// Existing responders authorize only the original Write.
    fn approve<'a>(
        &'a self,
        _root: &'a Path,
        _invocation: &'a InvocationContext,
        _owner: &'a AgentExecutionBinding,
        _call: &'a ToolCall,
        _binding: &'a ToolBindingSnapshot,
    ) -> JournalFuture<'a, ()> {
        Box::pin(async { Err(Error::Denied("native Write approval responder unavailable")) })
    }
}

pub use ToolApprovalResponder as WriteApprovalResponder;

tokio::task_local! {
    static RESPONDER: Arc<dyn ToolApprovalResponder>;
}

pub async fn with_responder<F: Future>(
    responder: Arc<dyn ToolApprovalResponder>,
    drive: F,
) -> F::Output {
    RESPONDER.scope(responder, drive).await
}

pub(super) struct ReviewedTool {
    tool: Arc<dyn Tool>,
    spec: ToolSpec,
    root: PathBuf,
    router: Arc<crate::operation_router::OperationRouterSlot>,
    shell: Option<ShellApprovalContext>,
}

impl ReviewedTool {
    pub(super) fn new(
        tool: Arc<dyn Tool>,
        root: &Path,
        router: Arc<crate::operation_router::OperationRouterSlot>,
        shell: Option<ShellApprovalContext>,
        catalog: Option<crate::ConfiguredCatalog<'_>>,
    ) -> aw_agent_core::Result<Self> {
        let mut spec = tool.spec();
        if let Some(catalog) = catalog {
            catalog.apply(Self::operation(shell), &mut spec)?;
        }
        if shell.is_some() {
            spec.parameters["properties"]["interactive"] = serde_json::json!({"const":false});
            spec.description.push_str(
                " Each command requires owner approval. Only the submitted stdin is available.",
            );
        }
        Ok(Self {
            tool,
            spec,
            root: root.to_owned(),
            router,
            shell,
        })
    }

    pub(super) fn declaration(&self) -> &ToolSpec {
        &self.spec
    }

    fn operation(shell: Option<ShellApprovalContext>) -> aw_tools::OperationId {
        if shell.is_some() {
            aw_tools::OperationId::Bash
        } else {
            aw_tools::OperationId::Fs(aw_tools::filesystem::schema::Tool::Write)
        }
    }

    fn require_local(&self, site: &str) -> aw_agent_core::Result<()> {
        self.router
            .require_reviewed_local(Self::operation(self.shell), site)
    }
}

impl NativeToolApproval for ReviewedTool {
    fn approve<'a>(
        &'a self,
        invocation: &'a InvocationContext,
        owner: &'a AgentExecutionBinding,
        call: &'a ToolCall,
        binding: &'a ToolBindingSnapshot,
    ) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            self.require_local(&binding.execution_site)?;
            let responder = RESPONDER
                .try_with(Arc::clone)
                .map_err(|_| Error::Denied("native tool approval responder unavailable"))?;
            responder
                .approve_tool(&self.root, invocation, owner, call, binding, self.shell)
                .await?;
            self.require_local(&binding.execution_site)
        })
    }
}

impl Tool for ReviewedTool {
    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn is_available(&self) -> bool {
        self.tool.is_available()
    }

    fn validate(&self, arguments: &Value) -> aw_agent_core::Result<()> {
        if self.shell.is_some() && arguments.get("interactive") == Some(&Value::Bool(true)) {
            return Err(Error::Denied(
                "reviewed Bash cannot accept post-launch input",
            ));
        }
        self.tool.validate(arguments)
    }

    fn native_approval(&self) -> Option<&dyn NativeToolApproval> {
        Some(self)
    }

    fn native_write_approval(&self) -> Option<&dyn NativeToolApproval> {
        self.shell.is_none().then_some(self)
    }

    fn execute_approved<'a>(
        &'a self,
        call: NativeToolCall<'a>,
        arguments: &'a Value,
    ) -> ToolFuture<'a> {
        Box::pin(async move {
            let context = call.into_approved_context(self, arguments)?;
            self.require_local(&context.execution_site)?;
            context.check_cancellation()?;
            self.tool.execute(context, arguments).await
        })
    }

    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async {
            Err(Error::Denied(
                "native tool requires its original approved dispatch",
            ))
        })
    }
}
