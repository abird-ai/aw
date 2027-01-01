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

pub(super) struct Image;

impl WorkerImage for Image {
    fn tool(&self, definition: &WorkerTool, port: Arc<dyn EffectPort>) -> Result<Arc<dyn Tool>> {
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
