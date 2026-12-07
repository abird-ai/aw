//! Scheduling and original receipt custody of the bound Control endpoint.
use super::*;
use aw_control::{CancelReceipt, SendOperation, TurnRef};
use aw_host::service::SendReceiptMetadata;
use std::future::Future;
use tokio::sync::OwnedSemaphorePermit;

/// Bound runtime adapter. Entered work keeps its dispatch permit through completion.
pub trait Endpoint: Send + Sync + 'static {
    fn watch(&self, request: Request) -> impl Future<Output = Response> + Send;
    fn dispatch_entered(
        self: Arc<Self>,
        request: Request,
        permit: OwnedSemaphorePermit,
    ) -> impl Future<Output = std::result::Result<Response, ControlError>> + Send;
    /// Re-read the original authorized Queue snapshot. At publication, also verify the key.
    fn task_receipt(
        self: Arc<Self>,
        _id: String,
        _key: Option<OperationKey>,
        _permit: OwnedSemaphorePermit,
    ) -> impl Future<
        Output = std::result::Result<Option<(SendOperation, SendReceiptMetadata)>, ControlError>,
    > + Send {
        std::future::ready(Err(tasks_unavailable()))
    }

    /// Deliver only to the original journaled Turn of this proved submission.
    fn cancel_task_turn(
        self: Arc<Self>,
        _turn: TurnRef,
        _cancel_key: OperationKey,
        _request_id: String,
        _proof: String,
        _permit: OwnedSemaphorePermit,
    ) -> impl Future<Output = std::result::Result<CancelReceipt, ControlError>> + Send {
        std::future::ready(Err(tasks_unavailable()))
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
            dispatch_ended(if mutating {
                EffectState::Unknown
            } else {
                EffectState::NotStarted
            })
        })
    }

    async fn task_receipt(
        self: Arc<Self>,
        id: String,
        key: Option<OperationKey>,
        permit: OwnedSemaphorePermit,
    ) -> std::result::Result<Option<(SendOperation, SendReceiptMetadata)>, ControlError> {
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            self.send_receipt_by_id(&id, key.as_ref())
        })
        .await
        .map_err(|_| dispatch_ended(EffectState::NotStarted))?
    }

    async fn cancel_task_turn(
        self: Arc<Self>,
        turn: TurnRef,
        cancel_key: OperationKey,
        request_id: String,
        proof: String,
        permit: OwnedSemaphorePermit,
    ) -> std::result::Result<CancelReceipt, ControlError> {
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            self.cancel_send_turn(&turn, &cancel_key, &request_id, &proof)
        })
        .await
        .map_err(|_| dispatch_ended(EffectState::Unknown))?
    }
}

fn tasks_unavailable() -> ControlError {
    control_error(
        ErrorCode::Unsupported,
        "MCP Tasks unavailable on this endpoint.",
        EffectState::NotStarted,
    )
}

fn dispatch_ended(effect: EffectState) -> ControlError {
    control_error(
        ErrorCode::Internal,
        "AW dispatch ended without a reliable response; inspect original state.",
        effect,
    )
}
