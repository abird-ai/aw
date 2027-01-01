//! Projection for explicitly granted MCP Tools. The authenticated connection
//! and live descriptor epoch never leave the owner.
use super::*;
use aw_agent_core::resident::{EffectPort, WorkerImage, WorkerTool};

pub(super) const MCP: &str = "aw.mcp.tool.v1";

pub struct WithMcpTools<I>(pub I);

impl<I: WorkerImage> WorkerImage for WithMcpTools<I> {
    fn tool(&self, definition: &WorkerTool, port: Arc<dyn EffectPort>) -> Result<Arc<dyn Tool>> {
        if definition.mcp_source.is_none() {
            return self.0.tool(definition, port);
        }
        if definition.implementation != MCP
            || definition.spec.effect != ToolEffect::Unknown
            || !definition.config.is_null()
        {
            return Err(Error::Denied("invalid resident MCP declaration"));
        }
        let spec = definition.spec.clone();
        check_schema_budget(&spec.parameters)?;
        let validator = jsonschema::draft202012::new(&spec.parameters)
            .map_err(|_| Error::Denied("invalid resident MCP schema"))?;
        Ok(Arc::new(Installed {
            spec,
            validator,
            port,
        }))
    }
}

struct Installed {
    spec: ToolSpec,
    validator: jsonschema::Validator,
    port: Arc<dyn EffectPort>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    text: Vec<String>,
    structured: Value,
    has_structured: bool,
    error: bool,
}

pub(super) fn reply(result: McpToolResult) -> Result<Value> {
    // Preserve an explicit null. Exclude result metadata and continuations.
    serde_json::to_value(Reply {
        text: result
            .content
            .into_iter()
            .map(text_block)
            .collect::<Result<_>>()?,
        has_structured: result.structured_content.is_some(),
        structured: result.structured_content.unwrap_or_default(),
        error: result.is_error,
    })
    .map_err(|_| Error::Protocol("invalid resident MCP result"))
}

impl Tool for Installed {
    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }
    fn validate(&self, args: &Value) -> Result<()> {
        validate_tool(&self.validator, args)
    }
    fn execute<'a>(&'a self, ctx: ToolContext, args: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            self.validate(args)?;
            let reply: Reply = serde_json::from_value(self.port.call(&ctx.call_id, args)?)
                .map_err(|_| Error::Protocol("invalid resident MCP reply"))?;
            text_projection(
                reply.text.into_iter().map(Ok),
                reply.has_structured.then_some(reply.structured),
                reply.error,
                ctx.result_budget_bytes,
            )
        })
    }
}
