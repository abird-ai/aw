//! MCP projection of an explicitly upgraded, same-user Linux owner.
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

/// Select tools on an existing finite Jobs attachment. The owner authorizes each call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum AttachedProfile {
    /// Inspect Job status, retained output and original operation receipts.
    #[default]
    Inspect,
    /// Also allow credited delivery and keyed output acknowledgement.
    Work,
}

/// Serve read-only MCP Inspect over stdin/stdout for an Agent on its running local owner.
pub async fn serve_stdio_attached_inspect(socket: &Path, origin: &AgentRef) -> Result<()> {
    serve_stdio_attached(socket, origin, AttachedProfile::Inspect).await
}

/// Serve the selected MCP profile over stdin/stdout on the exact running owner and Agent.
pub async fn serve_stdio_attached(
    socket: &Path,
    origin: &AgentRef,
    profile: AttachedProfile,
) -> Result<()> {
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
            Method::JobsAck,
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
    let endpoint = AttachedOwner {
        socket: socket.to_owned(),
        origin: origin.clone(),
        instance,
        profile,
        idle: Mutex::new(Some(client)),
    };
    let export = match profile {
        AttachedProfile::Inspect => ExportProfile::Inspect,
        AttachedProfile::Work => ExportProfile::Work,
    };
    ProjectedServer::project(Arc::new(endpoint), export, description, finite)?
        .serve(tokio::io::stdin(), tokio::io::stdout())
        .await
}

struct AttachedOwner {
    socket: PathBuf,
    origin: AgentRef,
    instance: String,
    profile: AttachedProfile,
    // Reuse one ordered connection between calls. Concurrent reads and waits take independent
    // verified connections so a wait or its cancellation cannot stall or poison another reader.
    idle: Mutex<Option<Connection>>,
}

impl AttachedOwner {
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

    async fn dispatch(&self, request: Request) -> Response {
        let mutating = request.call.is_mutating();
        let method = request.method();
        let id = request.id;
        let unavailable = || {
            control_error(
                ErrorCode::Unavailable,
                "Original local Control endpoint unavailable.",
                EffectState::NotStarted,
            )
        };
        if mutating && self.profile != AttachedProfile::Work {
            return Response::error(id, outside_profile());
        }
        let mut client = match self.checkout().await {
            Ok(client) => client,
            Err(aw_client::Error::Control(error)) => return Response::error(id, error),
            Err(_) => return Response::error(id, unavailable()),
        };
        let result = match (request.call, request.operation_key) {
            (Call::SystemDescribe(_), _) => {
                client.describe().await.map(ResultValue::SystemDescribe)
            }
            (Call::JobsList(get), _) => client.jobs_list(get).await.map(ResultValue::JobsList),
            (Call::JobsGet(get), _) if matches!(get.target, JobTarget::Finite(_)) => {
                client.jobs_get(get).await.map(ResultValue::JobsGet)
            }
            (Call::OperationsGet(get), _) => client
                .operation(&get.operation_key)
                .await
                .map(ResultValue::OperationsGet),
            (Call::JobsRead(get), _) => client
                .jobs_read(get)
                .await
                .map(|p| ResultValue::JobsRead(p.into())),
            (Call::JobsReadDelivery(get), _) => client
                .jobs_read_for_ack(get)
                .await
                .map(|p| ResultValue::JobsRead(p.into())),
            (Call::JobsReadBinary { request, for_ack }, _) => {
                let page = if for_ack {
                    client.jobs_read_binary_for_ack(request).await
                } else {
                    client.jobs_read_binary(request).await
                };
                page.map(|p| ResultValue::JobsRead(p.into()))
            }
            (Call::JobsAck(ack), Some(key)) => client
                .jobs_ack(key, ack)
                .await
                .map(|receipt| ResultValue::JobsAck(Box::new(receipt))),
            _ => Err(aw_client::Error::Control(outside_profile())),
        };
        // The SDK retains the socket on preflight rejection and verified owner responses.
        // A lost or invalid response poisons it after dispatch may have started.
        let connected = client.is_connected();
        if connected {
            self.idle.lock().expect("socket slot").get_or_insert(client);
        }
        match result {
            Ok(value) => Response::success(id, value),
            Err(aw_client::Error::Control(error)) => Response::error(id, error),
            Err(_) if mutating && !connected => Response::error(id, uncertain_delivery(method)),
            Err(_) => Response::error(id, unavailable()),
        }
    }
}

fn outside_profile() -> ControlError {
    control_error(
        ErrorCode::Unsupported,
        "Request outside the attached finite Jobs profile.",
        EffectState::NotStarted,
    )
}

fn uncertain_delivery(method: Method) -> ControlError {
    control_error(
        ErrorCode::UnknownOutcome,
        if method == Method::JobsAck {
            "Original ACK outcome unknown. Inspect aw_operations_get with the original operation_key."
        } else {
            "Output delivery credit is uncertain. Read again at the original offset before acknowledging."
        },
        EffectState::Unknown,
    )
}

impl Endpoint for AttachedOwner {
    async fn watch(&self, request: Request) -> Response {
        self.dispatch(request).await
    }

    async fn dispatch_entered(
        self: Arc<Self>,
        request: Request,
        permit: OwnedSemaphorePermit,
    ) -> std::result::Result<Response, ControlError> {
        if !request.call.is_mutating() {
            return Ok(self.dispatch(request).await);
        }
        // An entered ACK or delivery keeps its original socket and permit through MCP disconnect.
        let method = request.method();
        tokio::spawn(async move {
            let _permit = permit;
            self.dispatch(request).await
        })
        .await
        .map_err(|_| uncertain_delivery(method))
    }
}
