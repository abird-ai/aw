//! A connection window bounds SDK response futures as well as native dispatch.
use futures_util::StreamExt;
use rmcp::{
    model::{ClientJsonRpcMessage, ClientNotification, RequestId, ServerJsonRpcMessage},
    transport::{
        async_rw::{JsonRpcMessageCodec, JsonRpcMessageCodecError},
        sink_stream::SinkStreamTransport,
        Transport,
    },
    RoleServer,
};
use std::{
    collections::HashMap,
    future::Future,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::codec::{FramedRead, FramedWrite};

const MAX_PENDING_REQUESTS: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReplyState {
    Waiting,
    Writing,
    Cancelled,
}

enum Admission {
    Forward,
    Ignore,
    Reject,
}

#[derive(Default)]
struct Window {
    // Cancelled IDs remain bounded tombstones until disconnect. Reuse could
    // otherwise associate a late SDK handler reply with a different request.
    requests: HashMap<RequestId, ReplyState>,
    initialized: bool,
}

impl Window {
    fn accept(&mut self, message: &ClientJsonRpcMessage) -> Admission {
        match message {
            ClientJsonRpcMessage::Request(request) => {
                if self.requests.len() >= MAX_PENDING_REQUESTS
                    || self.requests.contains_key(&request.id)
                {
                    return Admission::Reject;
                }
                self.requests
                    .insert(request.id.clone(), ReplyState::Waiting);
                Admission::Forward
            }
            ClientJsonRpcMessage::Notification(notification) => {
                match &notification.notification {
                    ClientNotification::InitializedNotification(_) => {
                        if std::mem::replace(&mut self.initialized, true) {
                            Admission::Ignore
                        } else {
                            Admission::Forward
                        }
                    }
                    ClientNotification::CancelledNotification(cancelled) => {
                        if let Some(state) = cancelled
                            .params
                            .request_id
                            .as_ref()
                            .and_then(|id| self.requests.get_mut(id))
                        {
                            if *state == ReplyState::Waiting {
                                *state = ReplyState::Cancelled;
                                return Admission::Forward;
                            }
                        }
                        Admission::Ignore
                    }
                    // This adapter initiates no client requests or subscriptions.
                    _ => Admission::Ignore,
                }
            }
            _ => Admission::Ignore,
        }
    }

    fn start_reply(&mut self, message: &ServerJsonRpcMessage) -> (bool, Option<RequestId>) {
        let id = match message {
            ServerJsonRpcMessage::Response(response) => Some(&response.id),
            ServerJsonRpcMessage::Error(error) => error.id.as_ref(),
            _ => None,
        };
        let Some(id) = id else {
            return (true, None);
        };
        let Some(state) = self.requests.get_mut(id) else {
            return (false, None);
        };
        if *state != ReplyState::Waiting {
            return (false, None);
        }
        *state = ReplyState::Writing;
        (true, Some(id.clone()))
    }
}

struct Windowed<T> {
    inner: T,
    window: Arc<Mutex<Window>>,
}

impl<T> Transport<RoleServer> for Windowed<T>
where
    T: Transport<RoleServer, Error = JsonRpcMessageCodecError>,
{
    type Error = JsonRpcMessageCodecError;

    fn send(
        &mut self,
        message: ServerJsonRpcMessage,
    ) -> impl Future<Output = std::result::Result<(), Self::Error>> + Send + 'static {
        // Mark synchronously, before the SDK can enqueue another write future.
        let admitted = self
            .window
            .lock()
            .map(|mut window| window.start_reply(&message))
            .map_err(|_| std::io::Error::other("MCP connection window failed"));
        let send = self.inner.send(message);
        let window = self.window.clone();
        async move {
            let (send_reply, id) = admitted?;
            if !send_reply {
                return Ok(());
            }
            let result = send.await;
            if let Some(id) = id {
                window
                    .lock()
                    .map_err(|_| std::io::Error::other("MCP connection window failed"))?
                    .requests
                    .remove(&id);
            }
            result
        }
    }

    async fn receive(&mut self) -> Option<ClientJsonRpcMessage> {
        self.inner.receive().await
    }

    async fn close(&mut self) -> std::result::Result<(), Self::Error> {
        self.inner.close().await
    }
}

pub(super) fn bounded<Read, Write>(
    reader: Read,
    writer: Write,
) -> (
    impl Transport<RoleServer, Error = JsonRpcMessageCodecError> + 'static,
    Arc<AtomicBool>,
)
where
    Read: AsyncRead + Send + Unpin + 'static,
    Write: AsyncWrite + Send + Unpin + 'static,
{
    let window = Arc::new(Mutex::new(Window::default()));
    let receiving = window.clone();
    let invalid_input = Arc::new(AtomicBool::new(false));
    let invalid = invalid_input.clone();
    let stream = FramedRead::new(
        reader,
        JsonRpcMessageCodec::<ClientJsonRpcMessage>::new_with_max_length(
            super::MAX_MCP_REQUEST_BYTES,
        ),
    )
    .scan((), move |_, item| {
        let accepted = match item {
            Ok(message) => match receiving.lock().map(|mut window| window.accept(&message)) {
                Ok(Admission::Forward) => Some(Some(message)),
                Ok(Admission::Ignore) => Some(None),
                _ => None,
            },
            Err(_) => None,
        };
        if accepted.is_none() {
            invalid.store(true, Ordering::Release);
        }
        std::future::ready(accepted)
    })
    .filter_map(std::future::ready);
    let sink = FramedWrite::new(writer, JsonRpcMessageCodec::<ServerJsonRpcMessage>::new());
    (
        Windowed {
            inner: SinkStreamTransport::new(sink, stream),
            window,
        },
        invalid_input,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmcp::model::{ErrorData, NumberOrString};
    use tokio::io::AsyncWriteExt;

    #[tokio::test]
    async fn blocked_replies_keep_the_connection_window_bounded() {
        let (client, server) = tokio::io::duplex(256);
        let (_client_read, mut client_write) = tokio::io::split(client);
        let (reader, writer) = tokio::io::split(server);
        let (mut transport, invalid) = bounded(reader, writer);
        let writing = tokio::spawn(async move {
            for id in 0..16 {
                let request = format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"tools/list\",\"params\":{{}}}}\n"
                );
                client_write.write_all(request.as_bytes()).await.unwrap();
            }
            client_write
        });
        for _ in 0..16 {
            assert!(transport.receive().await.is_some());
        }
        let mut client_write = writing.await.unwrap();
        let reply = |id| {
            ServerJsonRpcMessage::error(
                ErrorData::invalid_params("x".repeat(4096), None),
                Some(NumberOrString::Number(id)),
            )
        };
        // Both the blocked writer and another reply queued behind its mutex
        // retain their slots even when the client cancels their request IDs.
        let mut first = tokio::spawn(transport.send(reply(0)));
        let queued = tokio::spawn(transport.send(reply(1)));
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(20), &mut first,)
                .await
                .is_err()
        );
        let cancellations = tokio::spawn(async move {
            for id in [0, 1, 2] {
                client_write
                    .write_all(
                        format!(
                            "{{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cancelled\",\"params\":{{\"requestId\":{id}}}}}\n"
                        )
                        .as_bytes(),
                    )
                    .await
                    .unwrap();
            }
            client_write
        });
        // Already-writing cancellations are ignored; only waiting ID 2 reaches
        // the SDK, once. Its tombstone prevents reuse and suppresses late replies.
        assert!(transport.receive().await.is_some());
        let mut client_write = cancellations.await.unwrap();
        tokio::time::timeout(
            std::time::Duration::from_millis(50),
            transport.send(reply(2)),
        )
        .await
        .unwrap()
        .unwrap();
        // Cancellation does not free a slot; reconnect when this window fills.
        client_write
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":16,\"method\":\"tools/list\"}\n")
            .await
            .unwrap();
        assert!(transport.receive().await.is_none());
        assert!(invalid.load(Ordering::Acquire));
        first.abort();
        queued.abort();
        let _ = first.await;
        let _ = queued.await;
    }
}
