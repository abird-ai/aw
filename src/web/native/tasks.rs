//! The MCP stream stays on the original owner. Each request re-enters the live local binding.
use super::*;
use aw_control::{
    AgentRef, Call, CancelReceipt, CancellableJobRef, ControlError, EffectState, ErrorCode,
    JobTarget, OperationKey, Request as ControlRequest, Response as ControlResponse, SendOperation,
    TurnRef,
};
use aw_host::service::SendReceiptMetadata;
use aw_mcp::server::{Endpoint, ProjectedServer};
use tokio::sync::OwnedSemaphorePermit;

pub(super) fn available(control: &LocalControl, selection: LocalControlOptions) -> bool {
    selection.agent_send
        && selection.observe_turns
        && selection.methods.writes.cancel
        && control.has_foreground_agent_send()
        && control.has_foreground_turn_cancellation()
        && control.has_persistent_store()
}

pub(super) struct BoundTasks {
    app: AppState,
    origin: AgentRef,
    control: LocalControl,
    projection: control::Projection,
}

pub(super) async fn bind(
    app: &AppState,
    origin: &AgentRef,
    selection: LocalControlOptions,
) -> ApiResult<ProjectedServer<BoundTasks>> {
    let unavailable = || ApiError(StatusCode::CONFLICT, "bound Agent MCP Tasks unavailable");
    let projection =
        control::Projection::new(selection, Some(protocol::ControlProfile::JobTargets));
    let binding = control::binding(app, Some(origin), projection).await?;
    if !available(&binding.control, selection) {
        return Err(unavailable());
    }
    ProjectedServer::bound_tasks(
        Arc::new(BoundTasks {
            app: app.clone(),
            origin: origin.clone(),
            control: binding.control,
            projection,
        }),
        binding.description,
    )
    .map_err(|_| unavailable())
}

fn unavailable() -> ControlError {
    ControlError::new(
        ErrorCode::Unavailable,
        "original MCP Tasks binding unavailable",
        EffectState::NotStarted,
    )
    .expect("bounded error")
}

impl BoundTasks {
    fn allows(&self, call: &Call) -> bool {
        match call {
            Call::AgentsSend(send) => send.agent_ref == self.origin,
            Call::OperationsGet(_) => true,
            Call::JobsGet(get) => {
                matches!(&get.target, JobTarget::Turn(t) if t.agent_ref() == self.origin.as_str())
            }
            Call::JobsCancel(cancel) => {
                matches!(&cancel.target, CancellableJobRef::Turn(t) if t.agent_ref() == self.origin.as_str())
            }
            _ => false,
        }
    }

    // The permit and original binding stay with entered work even if MCP loses the response.
    async fn with_control<T: Send + 'static>(
        self: Arc<Self>,
        permit: OwnedSemaphorePermit,
        mutating: bool,
        call: impl FnOnce(&LocalControl) -> std::result::Result<T, ControlError> + Send + 'static,
    ) -> std::result::Result<T, ControlError> {
        let binding = self.app.0.local_control.clone().read_owned().await;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let current = binding
                .as_ref()
                .filter(|c| auth_alive(&self.app) && Arc::ptr_eq(c, &self.control))
                .ok_or_else(unavailable)?;
            call(current)
        })
        .await
        .map_err(|_| {
            if mutating {
                ControlError::new(
                    ErrorCode::UnknownOutcome,
                    "MCP Tasks worker stopped; inspect original custody",
                    EffectState::Unknown,
                )
                .expect("bounded error")
            } else {
                unavailable()
            }
        })?
    }
}

impl Endpoint for BoundTasks {
    async fn watch(&self, request: ControlRequest) -> ControlResponse {
        if !self.allows(&request.call) {
            return ControlResponse::error(request.id, unavailable());
        }
        // Native conditional observation releases, then rechecks, the binding around a wait.
        control::dispatch(
            &self.app,
            &self.origin,
            &self.control,
            request,
            self.projection,
        )
        .await
    }

    async fn dispatch_entered(
        self: Arc<Self>,
        request: ControlRequest,
        permit: OwnedSemaphorePermit,
    ) -> std::result::Result<ControlResponse, ControlError> {
        if !self.allows(&request.call) {
            return Ok(ControlResponse::error(request.id, unavailable()));
        }
        self.with_control(permit, request.call.is_mutating(), move |c| {
            Ok(c.dispatch(request))
        })
        .await
    }

    async fn task_receipt(
        self: Arc<Self>,
        id: String,
        key: Option<OperationKey>,
        permit: OwnedSemaphorePermit,
    ) -> std::result::Result<Option<(SendOperation, SendReceiptMetadata)>, ControlError> {
        self.with_control(permit, false, move |c| {
            Ok(c.send_receipt_by_id(&id, key.as_ref())?
                .filter(|(send, _)| send.agent_ref.as_str() == c.origin_agent_ref()))
        })
        .await
    }

    async fn cancel_task_turn(
        self: Arc<Self>,
        turn: TurnRef,
        cancel_key: OperationKey,
        request_id: String,
        proof: String,
        permit: OwnedSemaphorePermit,
    ) -> std::result::Result<CancelReceipt, ControlError> {
        if turn.agent_ref() != self.origin.as_str() {
            return Err(unavailable());
        }
        self.with_control(permit, true, move |c| {
            c.cancel_send_turn(&turn, &cancel_key, &request_id, &proof)
        })
        .await
    }
}
