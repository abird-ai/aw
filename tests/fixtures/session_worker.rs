use aw_agent_core::{
    resident::{EffectPort, WorkerBinding, WorkerImage, WorkerTool},
    Error, JournalFuture, Result, Tool, ToolContext, ToolEffect, ToolFuture, ToolOutput, ToolSpec,
};
use serde_json::{json, Value};
use std::{
    net::SocketAddr,
    sync::{Arc, OnceLock},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub(super) const NAME: &str = "resident_pid";
const IMPLEMENTATION: &str = "test.resident-pid.v1";

// Explicit stdio peer, separate from the confined Session image.
pub(super) fn mcp() -> Result<()> {
    use rmcp::model::{
        CallToolResult, ContentBlock, DiscoverResult, ListToolsResult, ProtocolVersion,
        ServerCapabilities,
    };
    use std::io::{self, BufRead, Write};
    for line in io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line?).unwrap();
        let Some(id) = request.get("id") else {
            continue;
        };
        let result = match request["method"].as_str().unwrap() {
            "server/discover" => json!(DiscoverResult::new(
                vec![ProtocolVersion::V_2026_07_28],
                ServerCapabilities::builder().enable_tools().build(),
            )),
            "tools/list" => {
                let echo = serde_json::from_value(json!({
                    "name":"echo","description":"Echo only",
                    "inputSchema":{"type":"object","properties":{"text":{"type":"string"}},"required":["text"]}
                })).unwrap();
                json!(ListToolsResult::with_all_items(vec![echo]))
            }
            "tools/call" => {
                assert_eq!(request["params"]["name"], "echo");
                let text = request["params"]["arguments"]["text"].as_str().unwrap();
                json!(CallToolResult::success(vec![ContentBlock::text(text)]))
            }
            _ => panic!("unexpected fixture request"),
        };
        writeln!(
            io::stdout(),
            "{}",
            json!({"id":id,"jsonrpc":"2.0","result":result})
        )?;
    }
    Ok(())
}

pub(super) struct Image;

impl WorkerImage for Image {
    fn tool(&self, definition: &WorkerTool, port: Arc<dyn EffectPort>) -> Result<Arc<dyn Tool>> {
        if definition.implementation == STATE {
            return Ok(Arc::new(Counter {
                port: Some(port),
                ..Default::default()
            }));
        }
        if definition.implementation == PARENT {
            return Ok(Arc::new(Parent {
                separate: definition.config.as_bool().unwrap(),
                port: Some(port),
                ..Parent::default()
            }));
        }
        if definition.implementation != IMPLEMENTATION || definition.config != json!({}) {
            return Err(Error::Denied("unknown test Tool binding"));
        }
        Ok(Arc::new(Probe {
            port: Some(port),
            ..Probe::default()
        }))
    }
}

#[derive(Default)]
pub(super) struct Probe {
    direct: bool,
    port: Option<Arc<dyn EffectPort>>,
    pub(super) abort: OnceLock<(String, Value)>,
}

impl Probe {
    pub(super) fn direct() -> Self {
        Self {
            direct: true,
            ..Self::default()
        }
    }
}

impl Tool for Probe {
    fn worker_binding(&self) -> Option<WorkerBinding> {
        Some(WorkerBinding {
            implementation: IMPLEMENTATION.into(),
            config: json!({}),
        })
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: NAME.into(),
            description: "Report the process executing this Tool".into(),
            parameters: json!({
                "type": "object",
                "properties": {"abort": {"type": "boolean"}},
                "required": ["abort"],
                "additionalProperties": false
            }),
            effect: ToolEffect::Read,
        }
    }

    fn result_ceiling_bytes(&self) -> usize {
        1024
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        if arguments.as_object().is_some_and(|args| args.len() == 1)
            && arguments["abort"].is_boolean()
        {
            Ok(())
        } else {
            Err(Error::Denied("expected only a boolean abort flag"))
        }
    }

    // Owner-side witness: distinguish entry into the aborting body from earlier worker loss.
    fn worker_effect<'a>(
        &'a self,
        ctx: ToolContext,
        arguments: &'a Value,
        request: &'a Value,
    ) -> JournalFuture<'a, Value> {
        Box::pin(async move {
            assert_eq!(arguments, &json!({"abort": true}));
            self.abort
                .set((ctx.call_id, request.clone()))
                .expect("aborting Tool was replayed");
            Ok(Value::Null)
        })
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        let in_worker = self.port.is_some();
        assert!(
            in_worker || self.direct,
            "resident Tool executed in the owner"
        );
        Box::pin(async move {
            let pid = std::process::id();
            if arguments["abort"] == true {
                self.port
                    .as_ref()
                    .expect("only a worker may abort")
                    .call(&ctx.call_id, &json!(pid))?;
                std::process::abort();
            }
            Ok(ToolOutput::text(pid.to_string()))
        })
    }
}

pub(super) const STATE: &str = "worker_increment";

#[derive(Default)]
pub(super) struct Counter {
    port: Option<Arc<dyn EffectPort>>,
    pub(super) writer: OnceLock<aw_agent_core::NativeStateWriter<u64>>,
    pub(super) observed: std::sync::atomic::AtomicUsize,
}

impl aw_agent_core::Hook for Counter {
    fn name(&self) -> &str {
        "observe-increment"
    }
    fn wants_stage(&self, stage: aw_agent_core::HookStage) -> bool {
        stage == aw_agent_core::HookStage::Tool
    }
    fn on_hook<'a>(
        &'a self,
        _: aw_agent_core::HookContext<'a>,
        event: aw_agent_core::HookEvent,
    ) -> aw_agent_core::HookFuture<'a> {
        Box::pin(async move {
            if matches!(&event, aw_agent_core::HookEvent::ToolResult { call, receipt, .. }
                if call.name == STATE && !receipt.is_error)
            {
                self.observed
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            Ok(aw_agent_core::HookFlow::Next(Some(event)))
        })
    }
}

impl Tool for Counter {
    fn worker_binding(&self) -> Option<WorkerBinding> {
        Some(WorkerBinding {
            implementation: STATE.into(),
            config: Value::Null,
        })
    }
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: STATE.into(),
            effect: ToolEffect::Write,
            description: "Increment the counter".into(),
            parameters: json!({"type":"object","additionalProperties":false}),
        }
    }
    fn validate(&self, args: &Value) -> Result<()> {
        if args == &json!({}) {
            Ok(())
        } else {
            Err(Error::Denied("expected {}"))
        }
    }
    fn worker_write<'a>(
        &'a self,
        mut call: aw_agent_core::NativeToolCall<'a>,
        args: &'a Value,
        request: &'a Value,
    ) -> JournalFuture<'a, Value> {
        Box::pin(async move {
            self.validate(args)?;
            assert_eq!(request, args);
            let writer = self.writer.get().unwrap();
            let base = call.snapshot(writer).await?;
            call.replace(writer, &base, base.value + 1).await?;
            Ok(json!(base.value + 1))
        })
    }
    fn execute<'a>(&'a self, ctx: ToolContext, args: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            let value = self
                .port
                .as_ref()
                .expect("owner executed worker Write")
                .call(&ctx.call_id, args)?;
            Ok(ToolOutput::text(format!("published {value}")))
        })
    }
}

pub(super) const PARENT: &str = "worker_parent";

#[derive(Default)]
pub(super) struct Parent {
    separate: bool,
    port: Option<Arc<dyn EffectPort>>,
    pub(super) scope: OnceLock<Arc<aw_agent_core::AuthoredReadScope>>,
}

impl Parent {
    pub(super) fn install(agent: &mut aw_agent_core::Agent, separate: bool) -> Result<()> {
        let parent = Arc::new(Self {
            separate,
            ..Default::default()
        });
        agent.register_host_tool(parent.clone())?;
        let scope = agent
            .tool_binding_authority()
            .authorize_authored_read(PARENT, NAME)?;
        assert!(parent.scope.set(scope).is_ok());
        Ok(())
    }
}

impl Tool for Parent {
    fn worker_binding(&self) -> Option<WorkerBinding> {
        Some(WorkerBinding {
            implementation: PARENT.into(),
            config: json!(self.separate),
        })
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: PARENT.into(),
            ..Probe::default().spec()
        }
    }

    fn authored_read_scope(&self) -> Option<Arc<aw_agent_core::AuthoredReadScope>> {
        self.scope.get().cloned()
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        Probe::default().validate(arguments)
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            let output = self
                .port
                .as_ref()
                .expect("owner called authored parent")
                .read(&ctx.call_id, NAME, arguments.clone())
                .await?;
            assert_eq!(
                output.content != std::process::id().to_string(),
                self.separate
            );
            Ok(output)
        })
    }
}

// One bounded JSON response per connection. No proxies, redirects or cookie jar.
pub(super) async fn web_call(
    address: SocketAddr,
    path: &str,
    cookie: &str,
    body: Option<&Value>,
) -> Result<(Value, Option<String>)> {
    assert!(address.ip().is_loopback());
    let mut stream = tokio::net::TcpStream::connect(address).await?;
    let method = if body.is_some() { "POST" } else { "GET" };
    let body = body.map(Value::to_string).unwrap_or_default();
    let request = format!(
        "{method} /api/{path} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\n\
         Cookie: {cookie}\r\nContent-Type: application/json\r\nConnection: close\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await?;
    let mut response = String::new();
    stream
        .take(128 * 1024)
        .read_to_string(&mut response)
        .await?;
    let (headers, body) = response.split_once("\r\n\r\n").expect("HTTP response");
    let status = headers.lines().next().unwrap();
    assert!(status.starts_with("HTTP/1.1 20"), "{path}: {status}");
    let cookie = headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("set-cookie")
            .then(|| value.trim().split(';').next().unwrap().to_owned())
    });
    Ok((serde_json::from_str(body).expect("JSON response"), cookie))
}
