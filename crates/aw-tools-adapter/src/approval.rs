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
    ) -> JournalFuture<'a, ()>;

    /// Consume the host-only preimage for this exact approved write, if any.
    /// A missing required review must fail rather than become unconditional.
    fn take_write_base(
        &self,
        _ctx: &ToolContext,
    ) -> aw_agent_core::Result<Option<(u64, [u8; 32])>> {
        Ok(None)
    }
}

tokio::task_local! {
    static RESPONDER: Arc<dyn ToolApprovalResponder>;
}

pub async fn with_responder<F: Future>(
    responder: Arc<dyn ToolApprovalResponder>,
    drive: F,
) -> F::Output {
    RESPONDER.scope(responder, drive).await
}

pub(super) enum Reviewed {
    Write(Arc<crate::native_filesystem::FilesystemTool>),
    Bash(Arc<dyn Tool>, ShellApprovalContext),
}

impl Reviewed {
    fn tool(&self) -> &dyn Tool {
        match self {
            Self::Write(tool) => tool.as_ref(),
            Self::Bash(tool, _) => tool.as_ref(),
        }
    }

    fn shell(&self) -> Option<ShellApprovalContext> {
        match self {
            Self::Write(_) => None,
            Self::Bash(_, shell) => Some(*shell),
        }
    }
}

pub(super) struct ReviewedTool {
    tool: Reviewed,
    spec: ToolSpec,
    root: PathBuf,
    router: Arc<crate::operation_router::OperationRouterSlot>,
}

impl ReviewedTool {
    pub(super) fn new(
        tool: Reviewed,
        root: &Path,
        router: Arc<crate::operation_router::OperationRouterSlot>,
        catalog: Option<crate::ConfiguredCatalog<'_>>,
    ) -> aw_agent_core::Result<Self> {
        let shell = tool.shell();
        let mut spec = tool.tool().spec();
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
            .require_reviewed_local(Self::operation(self.tool.shell()), site)
    }
}

fn write_base(ctx: &ToolContext) -> aw_agent_core::Result<Option<(u64, [u8; 32])>> {
    RESPONDER
        .try_with(|responder| responder.take_write_base(ctx))
        .map_err(|_| Error::Denied("native write review unavailable"))?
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
                .approve_tool(
                    &self.root,
                    invocation,
                    owner,
                    call,
                    binding,
                    self.tool.shell(),
                )
                .await?;
            self.require_local(&binding.execution_site)
        })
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
            match &self.tool {
                Reviewed::Bash(tool, _) => tool.execute(context, arguments).await,
                Reviewed::Write(tool) => {
                    let base = write_base(&context)?;
                    tool.execute_with_base(context, arguments, base).await
                }
            }
        })
    }
}

impl Tool for ReviewedTool {
    fn worker_binding(&self) -> Option<aw_agent_core::resident::WorkerBinding> {
        self.tool.tool().worker_binding()
    }

    fn worker_preflight(&self, arguments: &Value) -> aw_agent_core::Result<()> {
        self.validate(arguments)
    }

    fn worker_write<'a>(
        &'a self,
        call: NativeToolCall<'a>,
        arguments: &'a Value,
        request: &'a Value,
    ) -> JournalFuture<'a, Value> {
        Box::pin(async move {
            let context = call.into_approved_context(self, arguments)?;
            self.require_local(&context.execution_site)?;
            context.check_cancellation()?;
            match &self.tool {
                Reviewed::Bash(tool, _) => tool.worker_effect(context, arguments, request).await,
                Reviewed::Write(tool) => {
                    let base = write_base(&context)?;
                    tool.publish(context, arguments, request, base).await
                }
            }
        })
    }

    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn is_available(&self) -> bool {
        self.tool.tool().is_available()
    }

    fn validate(&self, arguments: &Value) -> aw_agent_core::Result<()> {
        if self.tool.shell().is_some() && arguments.get("interactive") == Some(&Value::Bool(true)) {
            return Err(Error::Denied(
                "reviewed Bash cannot accept post-launch input",
            ));
        }
        self.tool.tool().validate(arguments)
    }

    fn native_approval(&self) -> Option<&dyn NativeToolApproval> {
        Some(self)
    }

    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async {
            Err(Error::Denied(
                "native tool requires its original approved dispatch",
            ))
        })
    }
}
