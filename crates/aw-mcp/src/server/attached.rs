//! Read-only MCP projection of an explicitly upgraded, same-user Linux owner.
use super::*;
use aw_client::{Client, StdioClient};
use aw_control::{AgentRef, JobTarget};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};
use tokio::{
    net::unix::{OwnedReadHalf, OwnedWriteHalf},
    sync::OwnedSemaphorePermit,
};

type Connection = StdioClient<OwnedReadHalf, OwnedWriteHalf>;

/// Serve MCP Inspect over stdin/stdout for the exact Agent of a running local owner.
pub async fn serve_stdio_attached_inspect(socket: &Path, origin: &AgentRef) -> Result<()> {
    let owner = Client::connect(socket)
        .await
        .map_err(|_| Error::Transport("cannot connect to the selected local owner"))?;
    let instance = owner.hello().instance.clone();
    let client = owner
        .into_control(origin)
        .await
        .map_err(|_| Error::Denied("local owner did not accept the requested Control origin"))?;
    let mut description = client.description().clone();
    description.capabilities.methods.retain(|name| {
        [
            Method::SystemDescribe,
            Method::JobsList,
            Method::JobsGet,
            Method::JobsRead,
            Method::OperationsGet,
        ]
        .iter()
        .any(|method| name == method.as_str())
    });
    let finite = FiniteExports {
        roots_only: true,
        binary_read: client.supports_binary_read(),
        cancel: false,
    };
    let endpoint = AttachedInspect {
        socket: socket.to_owned(),
        origin: origin.clone(),
        instance,
        idle: Mutex::new(Some(client)),
    };
    ProjectedServer::project(
        Arc::new(endpoint),
        ExportProfile::Inspect,
        description,
        finite,
    )?
    .serve(tokio::io::stdin(), tokio::io::stdout())
    .await
}

struct AttachedInspect {
    socket: PathBuf,
    origin: AgentRef,
    instance: String,
    // Reuse one ordered connection between calls. Concurrent reads and waits take independent
    // verified connections so a wait or its cancellation cannot stall or poison another reader.
    idle: Mutex<Option<Connection>>,
}

impl AttachedInspect {
    async fn checkout(&self) -> aw_client::Result<Connection> {
        if let Some(client) = self.idle.lock().expect("socket slot").take() {
            return Ok(client);
        }
        let owner = Client::connect(&self.socket).await?;
        if owner.hello().instance != self.instance {
            return Err(aw_client::Error::Protocol(
                "original owner instance changed",
            ));
        }
        owner.into_control(&self.origin).await
    }

    async fn read(&self, request: Request) -> Response {
        let id = request.id;
        let result = async {
            let mut client = self.checkout().await?;
            let value = match request.call {
                Call::SystemDescribe(_) => client.describe().await.map(ResultValue::SystemDescribe),
                Call::JobsList(get) => client.jobs_list(get).await.map(ResultValue::JobsList),
                Call::JobsGet(get) if matches!(get.target, JobTarget::Finite(_)) => {
                    client.jobs_get(get).await.map(ResultValue::JobsGet)
                }
                Call::OperationsGet(get) => client
                    .operation(&get.operation_key)
                    .await
                    .map(ResultValue::OperationsGet),
                Call::JobsRead(get) => client
                    .jobs_read(get)
                    .await
                    .map(|p| ResultValue::JobsRead(p.into())),
                Call::JobsReadBinary {
                    request,
                    for_ack: false,
                } => client
                    .jobs_read_binary(request)
                    .await
                    .map(|p| ResultValue::JobsRead(p.into())),
                _ => Err(aw_client::Error::Control(control_error(
                    ErrorCode::Unsupported,
                    "Request outside the attached finite Inspect profile.",
                    EffectState::NotStarted,
                ))),
            };
            if client.is_connected() {
                self.idle.lock().expect("socket slot").get_or_insert(client);
            }
            value
        }
        .await;
        match result {
            Ok(value) => Response::success(id, value),
            Err(aw_client::Error::Control(error)) => Response::error(id, error),
            Err(_) => Response::error(
                id,
                control_error(
                    ErrorCode::Unavailable,
                    "Original local Control read unavailable.",
                    EffectState::NotStarted,
                ),
            ),
        }
    }
}

impl Endpoint for AttachedInspect {
    async fn watch(&self, request: Request) -> Response {
        self.read(request).await
    }

    async fn dispatch_entered(
        self: Arc<Self>,
        request: Request,
        _permit: OwnedSemaphorePermit,
    ) -> std::result::Result<Response, ControlError> {
        Ok(self.read(request).await)
    }
}
