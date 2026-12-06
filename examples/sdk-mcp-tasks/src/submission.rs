use super::{Action, Result};
use aw_control::{
    AgentRef, Call, ControlError, GetOperationRequest, InputSubmission, OperationKey,
    OperationLookup, OperationView, QueueState, SendTextRequest,
};
use rmcp::{
    model::{CallToolRequestParams, CallToolResponse, CallToolResult, GetTaskParams, TaskPayload},
    Peer, RoleClient,
};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

#[cfg(test)]
mod tests;

type Client = Peer<RoleClient>;

async fn emit(value: Value) -> Result<()> {
    let mut out = tokio::io::stdout();
    out.write_all(format!("{value}\n").as_bytes()).await?;
    Ok(out.flush().await?)
}

pub(super) fn check_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 1024 || id.chars().any(char::is_control) {
        return Err("invalid opaque task ID".into());
    }
    Ok(())
}

fn tool(name: &'static str, args: impl Serialize) -> Result<CallToolRequestParams> {
    let Value::Object(args) = serde_json::to_value(args)? else {
        return Err("expected tool arguments".into());
    };
    Ok(CallToolRequestParams::new(name).with_arguments(args))
}

fn content<T: DeserializeOwned>(result: CallToolResult) -> Result<T> {
    if result.result_type.is_some_and(|kind| !kind.is_complete()) {
        return Err("expected modern complete tool result".into());
    }
    let value = result
        .structured_content
        .ok_or("missing AW structuredContent")?;
    if result.is_error == Some(true) {
        let error: ControlError = serde_json::from_value(value)?;
        error.validate()?;
        return Err(format!(
            "AW tool error: {:?}, effect_state={:?}",
            error.code, error.effect_state
        )
        .into());
    }
    Ok(serde_json::from_value(value)?)
}

fn recovered(
    lookup: OperationLookup,
    key: &OperationKey,
    target: &AgentRef,
) -> Result<Option<InputSubmission>> {
    lookup.validate()?;
    if &lookup.operation_key != key {
        return Err("operation key mismatch".into());
    }
    match lookup.operation {
        None => Ok(None), // Absence is not not_started and never enables another send.
        Some(OperationView::AgentsSend(send)) if send.agent_ref == *target => {
            Ok(Some(send.receipt))
        }
        Some(_) => Err("key belongs to another method or target".into()),
    }
}

pub(super) async fn run(client: &Client, action: &Action, max_polls: u8) -> Result<()> {
    let required = match action {
        Action::Send { .. } => Some("aw_agents_send"),
        Action::Recover { .. } => Some("aw_operations_get"),
        Action::Poll { .. } => None,
    };
    if let Some(name) = required {
        let page = client.list_tools(None).await?;
        if !page.tools.iter().any(|tool| tool.name == name) {
            return Err("required tool absent from the AW profile's single catalog page".into());
        }
    }
    match action {
        Action::Send { agent, key, text } => {
            let send = SendTextRequest {
                agent_ref: agent.clone(),
                text: text.clone(),
                expected_revision: None,
            };
            Call::AgentsSend(send.clone()).validate()?;
            let mut params = tool("aw_agents_send", send)?;
            params
                .arguments
                .as_mut()
                .expect("tool supplied an object")
                .insert("operation_key".into(), json!(key));
            // Exactly one mutation, even if its transport reply is lost or unusable.
            match client.call_tool_once(params).await? {
                CallToolResponse::Task(seed) => {
                    let task = seed.task;
                    check_id(&task.task_id)?;
                    emit(
                        json!({"event":"submitted", "operation_key":key, "task_id":task.task_id, "status":task.status}),
                    ).await?;
                    poll(client, &task.task_id, max_polls, task.poll_interval_ms).await
                }
                CallToolResponse::Complete(result) => {
                    // Preserve a factual ordinary receipt rather than pretending no work happened.
                    let receipt: InputSubmission = content(result)?;
                    receipt.validate()?;
                    emit(
                        json!({"event":"receipt_without_task","operation_key":key,"receipt":receipt}),
                    ).await
                }
                _ => Err("unexpected interactive AW send reply".into()),
            }
        }
        Action::Poll { task_id } => poll(client, task_id, max_polls, None).await,
        Action::Recover { agent, key } => {
            let params = tool(
                "aw_operations_get",
                GetOperationRequest {
                    operation_key: key.clone(),
                },
            )?;
            let CallToolResponse::Complete(result) = client.call_tool_once(params).await? else {
                return Err("expected an ordinary operation lookup".into());
            };
            let receipt = recovered(content(result)?, key, agent)?;
            emit(
                json!({"event":"recovery", "operation_key":key, "agent_ref":agent, "receipt":receipt}),
            ).await
        }
    }
}

pub(super) async fn poll_limit(id: &str, polls: u8) -> Result<()> {
    emit(json!({"event":"poll_limit", "task_id":id, "polls":polls})).await
}

async fn poll(client: &Client, id: &str, max: u8, mut interval_ms: Option<u64>) -> Result<()> {
    for _ in 0..max {
        if let Some(ms) = interval_ms {
            if ms > super::WINDOW.as_millis() as u64 {
                return Err("next poll outside the client window; retain the task ID".into());
            }
            tokio::time::sleep(Duration::from_millis(ms.max(1))).await;
        }
        let result = client.get_task(GetTaskParams::new(id)).await?;
        let detail = result.task;
        if !result.result_type.is_complete() || detail.task.task_id != id {
            return Err("mismatched Task reply".into());
        }
        let mut event = json!({"event":"observation", "task_id":id, "status":detail.status()});
        match detail.payload {
            TaskPayload::Working => {
                emit(event).await?;
                interval_ms = Some(detail.task.poll_interval_ms.unwrap_or(1000));
            }
            TaskPayload::Completed { result } => {
                let receipt: InputSubmission =
                    content(serde_json::from_value(Value::Object(result))?)?;
                receipt.validate()?;
                if !matches!(receipt.state, QueueState::Settled | QueueState::Inspected) {
                    return Err("completed Task without a terminal AW submission receipt".into());
                }
                event["receipt"] = json!(receipt);
                return emit(event).await;
            }
            TaskPayload::Cancelled => return emit(event).await,
            _ => {
                emit(event).await?;
                return Err(
                    "this client cannot continue the reported status; inspect original custody"
                        .into(),
                );
            }
        }
    }
    poll_limit(id, max).await
}
