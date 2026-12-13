//! A Process may request one host-encoded child of the original native Tool.
use super::{callback::fault_frame, discovery, tool_inspect::tool_pin, Error, Result};
use aw_agent_core::{AuthoredReadRequest, NativeReadPort, PreparedNativeRead};
use aw_control::process_extension::{
    self as wire, Body, DefinitionRef, Fault, Reply, Token, ToolCallReply,
};

pub(super) struct ReadCall<'p, 'turn> {
    pin: DefinitionRef,
    read: PreparedNativeRead<'p, 'turn>,
}

impl<'p, 'turn> ReadCall<'p, 'turn> {
    pub(super) async fn prepare(
        port: &'p mut NativeReadPort<'turn>,
        request: impl AuthoredReadRequest,
    ) -> Result<(Self, Body)> {
        let mut read = port.prepare_typed(request)?;
        let (source, name, version) = read.pinned_tool().ok_or(Error::Denied(
            "Process Read requires a version-pinned native Tool",
        ))?;
        let pin = tool_pin(source, name, version)?;
        if !read.arguments().is_object() {
            return Err(Error::Denied("Process Read requires an arguments object"));
        }
        Body::validate_input(read.arguments())
            .map_err(|_| Error::Limit("Process Read arguments exceed input bound"))?;
        let input = Body::new(serde_json::json!({"tool":pin, "arguments":read.arguments()}))
            .map_err(|_| Error::Limit("Process Read exceeds Action input bound"))?;
        read.revalidate().await?;
        Ok((Self { pin, read }, input))
    }

    pub(super) async fn reply(
        self,
        id: Token,
        invocation: &Token,
        tool: &DefinitionRef,
        arguments: &Body,
    ) -> Result<Vec<u8>> {
        if tool != &self.pin || arguments.get() != self.read.arguments() {
            return fault_frame(id, Fault::PermissionDenied);
        }
        // Dispatch the retained request, never decoded child arguments. A lost
        // acknowledgement must unwind to the original owner, not invite retry.
        let record = self.read.invoke().await?;
        let output = record
            .output
            .as_ref()
            .ok_or(Error::Storage("missing authored Read output"))?;
        if output.validate().is_err() {
            return fault_frame(id, Fault::LimitExceeded);
        }
        let Ok(output) = Body::new(serde_json::json!(output)) else {
            return fault_frame(id, Fault::LimitExceeded);
        };
        let result = ToolCallReply {
            invocation: invocation.clone(),
            tool: self.pin,
            receipt: Token::new(&record.call.id)
                .map_err(|_| Error::Storage("invalid authored Read ID"))?,
            output,
        };
        if result.validate_size().is_err() {
            return fault_frame(id, Fault::LimitExceeded);
        }
        discovery::frame(&Reply {
            v: wire::ABI,
            id,
            ok: true,
            result: Some(result),
            error: None,
        })
    }
}
