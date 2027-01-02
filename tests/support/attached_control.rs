use aw::{agent_jobs, headless};
use aw_agent_core::{AgentEvent, CancellationToken, Error, Result, TurnRecord as Turn};
#[cfg(feature = "client")]
use aw_control::AgentRef;
use aw_host::Control;
use std::{
    io::{self, Write},
    sync::Arc,
};

/// The greeting reaches the client, but the first control reply is lost.
#[derive(Default)]
struct LostReply {
    hello_complete: bool,
    reply_attempted: bool,
}
impl Write for LostReply {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.hello_complete {
            self.reply_attempted = true;
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "fixture reply lost",
            ));
        }
        self.hello_complete = bytes.contains(&b'\n');
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn lose_reply(driver: &mut Driver, request: &aw_control::Request) {
    let mut input = serde_json::to_vec(request).unwrap();
    input.push(b'\n');
    let mut lost = LostReply::default();
    let result = headless::serve_stdio(driver, io::Cursor::new(input), &mut lost, false);
    assert!(matches!(result, Err(Error::Io(error)) if error.kind() == io::ErrorKind::BrokenPipe));
    assert!(lost.hello_complete && lost.reply_attempted);
}

pub(crate) struct Driver(pub(crate) Arc<Control<agent_jobs::Router>>);
impl headless::Driver for Driver {
    fn prompt(
        &mut self,
        _: String,
        _: CancellationToken,
        _: &mut (dyn FnMut(&AgentEvent) -> Result<()> + Send),
    ) -> Result<Turn> {
        Err(Error::Denied("fixture exposes typed control only"))
    }
    fn state(&self) -> headless::State {
        headless::State {
            profile: "fixture".into(),
            model: None,
            session: None,
            next_turn: 1,
            turn_count: 0,
            needs_reconciliation: false,
            tool_names: vec![],
        }
    }
    fn turns(&self) -> &[Turn] {
        &[]
    }
    fn control_port(&self) -> Option<Arc<dyn headless::ControlPort>> {
        Some(self.0.clone())
    }
}

#[cfg(feature = "client")]
pub(crate) type AttachedClient =
    aw_client::StdioClient<tokio::net::unix::OwnedReadHalf, tokio::net::unix::OwnedWriteHalf>;

#[cfg(feature = "client")]
pub(crate) async fn attach(
    control: Arc<Control<agent_jobs::Router>>,
    origin: &AgentRef,
) -> (AttachedClient, std::thread::JoinHandle<()>) {
    let (socket, peer) = std::os::unix::net::UnixStream::pair().unwrap();
    socket.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        headless::serve_stdio(&mut Driver(control), peer.try_clone().unwrap(), peer, false).unwrap()
    });
    let (reader, writer) = tokio::net::UnixStream::from_std(socket)
        .unwrap()
        .into_split();
    let client = aw_client::StdioClient::attach_to(reader, writer, origin)
        .await
        .unwrap();
    (client, server)
}

#[cfg(feature = "mcp-server")]
pub(crate) async fn mcp_call(
    client: &rmcp::Peer<rmcp::RoleClient>,
    name: &'static str,
    arguments: serde_json::Value,
) -> serde_json::Value {
    let serde_json::Value::Object(arguments) = arguments else {
        panic!("expected MCP tool arguments")
    };
    let response = client
        .call_tool_once(rmcp::model::CallToolRequestParams::new(name).with_arguments(arguments))
        .await
        .unwrap();
    let rmcp::model::CallToolResponse::Complete(result) = response else {
        panic!("expected completed {name}")
    };
    assert_eq!(result.is_error, Some(false), "{name}: {result:?}");
    result.structured_content.unwrap()
}
