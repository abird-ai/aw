//! Scheduling and original receipt custody of the bound Control endpoint.
use super::*;
use aw_host::service::SendReceiptMetadata;
use std::future::Future;
use tokio::sync::OwnedSemaphorePermit;

pub trait Endpoint: Send + Sync + 'static {
    fn watch(&self, request: Request) -> impl Future<Output = Response> + Send;
    fn dispatch_entered(
        self: Arc<Self>,
        request: Request,
        permit: OwnedSemaphorePermit,
    ) -> impl Future<Output = std::result::Result<Response, ControlError>> + Send;
    fn task_receipt(
        &self,
        _id: &str,
        _key: Option<&OperationKey>,
    ) -> std::result::Result<Option<(aw_control::SendOperation, SendReceiptMetadata)>, ControlError>
    {
        Err(control_error(
            ErrorCode::Unsupported,
            "MCP Tasks unavailable on this endpoint.",
            EffectState::NotStarted,
        ))
    }
}

impl<R> Endpoint for Control<R>
where
    R: InputRuntime + Send + Sync + 'static + ?Sized,
    R::Owner: AgentExecutionOwner,
{
    async fn watch(&self, request: Request) -> Response {
        self.dispatch_async(request).await
    }

    async fn dispatch_entered(
        self: Arc<Self>,
        request: Request,
        permit: OwnedSemaphorePermit,
    ) -> std::result::Result<Response, ControlError> {
        let mutating = request.call.is_mutating();
        // An entered native effect holds its permit to completion even across transport loss.
        let dispatched = if matches!(
            request.method(),
            Method::AgentsClose | Method::EventsRead | Method::JobsSend
        ) {
            tokio::spawn(async move {
                let _permit = permit;
                self.dispatch_async(request).await
            })
            .await
        } else {
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                self.dispatch(request)
            })
            .await
        };
        dispatched.map_err(|_| {
            control_error(
                ErrorCode::Internal,
                "AW dispatch ended without a reliable response; inspect original state.",
                if mutating {
                    EffectState::Unknown
                } else {
                    EffectState::NotStarted
                },
            )
        })
    }

    fn task_receipt(
        &self,
        id: &str,
        key: Option<&OperationKey>,
    ) -> std::result::Result<Option<(aw_control::SendOperation, SendReceiptMetadata)>, ControlError>
    {
        self.send_receipt_by_id(id, key)
    }
}
