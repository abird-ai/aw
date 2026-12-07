//! One projection over an original Queue submission. No worker, status cache or task registry.
use super::*;

use aw_control::{ControlState, QueueState, SendOperation};
use rmcp::model::{
    CreateTaskResult, DetailedTask, GetTaskResult, Task, TaskPayload, TaskStatus,
    TASKS_EXTENSION_ID,
};

#[cfg(test)]
mod tests;

pub(super) const METHODS: [Method; 4] = [
    Method::AgentsSend,
    Method::OperationsGet,
    Method::JobsGet,
    Method::JobsCancel,
];

pub(super) fn negotiated(
    context: &RequestContext<RoleServer>,
) -> std::result::Result<bool, ErrorData> {
    let caps = context.client_capabilities().and_then(|c| c.extensions);
    match caps.as_ref().and_then(|ext| ext.get(TASKS_EXTENSION_ID)) {
        None => Ok(false),
        Some(options)
            if options.is_empty()
                && context.protocol_version() == Some(ProtocolVersion::V_2026_07_28) =>
        {
            Ok(true)
        }
        Some(_) => Err(ErrorData::invalid_params(
            "Unsupported Tasks extension settings or version",
            None,
        )),
    }
}

fn missing() -> ErrorData {
    ErrorData::invalid_params("AW task not found or inaccessible", None)
}

fn internal() -> ErrorData {
    ErrorData::internal_error("Cannot read the original AW submission", None)
}

fn hex64(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(super) struct Snapshot {
    task: Task,
    send: SendOperation,
}

impl Snapshot {
    fn new(send: SendOperation, created: String, updated: String, proof: String) -> Self {
        let (status, message) = match send.receipt.state {
            QueueState::Pending => (TaskStatus::Working, "Queued; no Turn allocated."),
            QueueState::Claimed => (TaskStatus::Working, "Claimed; not settled."),
            QueueState::Accepted => (TaskStatus::Working, "Input accepted; not settled."),
            QueueState::Settled => (
                TaskStatus::Completed,
                "Queue settled. Read the exact Turn for its execution outcome.",
            ),
            QueueState::Inspected => (
                TaskStatus::Completed,
                "Queue retired by inspection; this does not resolve uncertain effects.",
            ),
            QueueState::Deleted => (TaskStatus::Cancelled, "Pending input deleted before claim."),
        };
        let id = format!("{}.{proof}", send.receipt.request_id);
        let mut task = Task::new(id, status, created, updated).with_status_message(message);
        if !status.is_terminal() {
            task.poll_interval_ms = Some(1000);
        }
        Self { task, send }
    }

    pub(super) fn detail(self) -> std::result::Result<GetTaskResult, ErrorData> {
        let payload = match self.task.status {
            TaskStatus::Completed => {
                let response =
                    Response::success(internal_id(), ResultValue::AgentsSend(self.send.receipt));
                let CallToolResponse::Complete(result) =
                    project_response(Method::AgentsSend.is_mutating(), response)
                else {
                    return Err(internal());
                };
                let Value::Object(result) = serde_json::to_value(result).map_err(|_| internal())?
                else {
                    return Err(internal());
                };
                TaskPayload::Completed { result }
            }
            TaskStatus::Working => TaskPayload::Working,
            TaskStatus::Cancelled => TaskPayload::Cancelled,
            _ => return Err(internal()),
        };
        let result = GetTaskResult::new(DetailedTask::new(self.task, payload));
        if !json_len(&result).is_ok_and(|n| n <= MAX_TOOL_RESULT_BYTES) {
            return Err(internal());
        }
        Ok(result)
    }
}

impl<E: Endpoint> ProjectedServer<E> {
    async fn submission(
        &self,
        id: &str,
        expected_key: Option<OperationKey>,
        stop: &CancellationToken,
    ) -> std::result::Result<Option<Snapshot>, ControlError> {
        let permit = self.dispatch_permit(stop)?;
        let read = self
            .control
            .clone()
            .task_receipt(id.to_owned(), expected_key, permit)
            .await?;
        Ok(read.map(|(send, meta)| {
            Snapshot::new(send, meta.created_at, meta.last_updated_at, meta.proof)
        }))
    }

    pub(super) async fn seed_task(
        &self,
        response: Response,
        key: OperationKey,
        stop: &CancellationToken,
    ) -> CallToolResponse {
        let Outcome::Result(ResultValue::AgentsSend(receipt)) = &response.outcome else {
            return project_response(Method::AgentsSend.is_mutating(), response);
        };
        // Re-read durable custody with fresh authority before disclosing any handle.
        match self.submission(&receipt.request_id, Some(key), stop).await {
            Ok(Some(snapshot)) if snapshot.send.receipt.request_id == receipt.request_id => CreateTaskResult::new(snapshot.task).into(),
            _ => tool_error(control_error(ErrorCode::Unavailable,
                "Submission accepted, but its Task cannot be disclosed. Inspect aw_operations_get with the original key.", EffectState::Accepted)),
        }
    }

    pub(super) async fn lookup_task(
        &self,
        task_id: &str,
        context: &RequestContext<RoleServer>,
    ) -> std::result::Result<Snapshot, ErrorData> {
        if self.profile != ExportProfile::Tasks || !negotiated(context)? {
            return Err(missing());
        }
        let (id, proof) = task_id.split_once('.').ok_or_else(missing)?;
        if !id.strip_prefix("ho_").is_some_and(hex64) || !hex64(proof) {
            return Err(missing());
        }
        self.submission(id, None, &context.ct)
            .await
            .map_err(|error| match error.code {
                ErrorCode::PermissionDenied | ErrorCode::NotFoundOrInaccessible => missing(),
                _ => internal(),
            })?
            .filter(|snapshot| snapshot.task.task_id == task_id)
            .ok_or_else(missing)
    }

    pub(super) async fn signal_task(
        &self,
        snapshot: Snapshot,
        stop: &CancellationToken,
    ) -> std::result::Result<(), ErrorData> {
        let send = snapshot.send;
        if !matches!(
            send.receipt.state,
            QueueState::Claimed | QueueState::Accepted
        ) {
            // Cooperative intent ACK, not a deferred cancel or assertion of disposition.
            return Ok(());
        }
        let turn = send
            .agent_ref
            .turn_ref(send.receipt.turn_id.ok_or_else(internal)?)
            .map_err(|_| internal())?;
        let (id, proof) = snapshot.task.task_id.split_once('.').ok_or_else(internal)?;
        let key = OperationKey::new(id.strip_prefix("ho_").ok_or_else(internal)?)
            .map_err(|_| internal())?;
        let permit = self.dispatch_permit(stop).map_err(cancel_error)?;
        let receipt = self
            .control
            .clone()
            .cancel_task_turn(turn, key, send.receipt.request_id, proof.to_owned(), permit)
            .await
            .map_err(cancel_error)?;
        if receipt.state == ControlState::Applied {
            Ok(())
        } else {
            Err(ErrorData::internal_error(
                "Cancel not confirmed; inspect its original AW operation receipt.",
                None,
            ))
        }
    }
}

fn cancel_error(error: ControlError) -> ErrorData {
    ErrorData::internal_error(
        "Cannot confirm AW cancellation; inspect the original operation and Turn.",
        serde_json::to_value(error).ok(),
    )
}
