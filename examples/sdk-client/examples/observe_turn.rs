//! Observe a saved foreground Turn or request exact cancellation on its original Linux owner.
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use aw_client::{
        contracts::{
            AgentRef, CancelJobRequest, GetJobRequest, JobVersion, OperationKey, OperationView,
            TurnRef,
        },
        Client,
    };

    const USAGE: &str =
        "observe_turn SOCKET TURN_REF [AFTER [WAIT_MS] | --cancel KEY | --receipt KEY]";
    let mut args = std::env::args_os().skip(1);
    let socket = std::path::PathBuf::from(args.next().ok_or(USAGE)?);
    let turn = TurnRef::new(args.next().ok_or(USAGE)?.to_str().ok_or(USAGE)?)?;
    let origin = AgentRef::new(turn.agent_ref())?;
    let options = args
        .map(|s| s.into_string().map_err(|_| USAGE))
        .collect::<Result<Vec<_>, _>>()?;
    let mut client = Client::connect(&socket)
        .await?
        .into_control(&origin)
        .await?;
    let result = match options.as_slice() {
        [action, key] if action == "--cancel" => {
            if !client.supports_turn_cancel() {
                return Err("owner does not export Turn cancellation on this attachment".into());
            }
            let request = CancelJobRequest {
                target: turn.into(),
                expected_revision: None,
            };
            serde_json::to_string(&client.jobs_cancel(OperationKey::new(key)?, request).await?)?
        }
        [action, key] if action == "--receipt" => {
            let operation = client.operation_ref(&OperationKey::new(key)?);
            let receipt = client
                .operation_receipt(&operation)
                .await?
                .and_then(|r| r.value);
            let Some(OperationView::JobsCancel(receipt)) = receipt else {
                return Err(
                    "original cancellation receipt unavailable for this owner, origin and key"
                        .into(),
                );
            };
            if receipt.target.as_str() != turn.as_str() {
                return Err("original cancellation receipt belongs to a different target".into());
            }
            serde_json::to_string(&receipt)?
        }
        [] | [_] | [_, _] => {
            if !client.supports_turn_observation() {
                return Err("owner does not export Turn observation on this attachment".into());
            }
            let mut request = GetJobRequest::from(turn);
            if let Some(after) = options.first() {
                request.after = Some(JobVersion::new(after)?);
            }
            if let Some(wait) = options.get(1) {
                request.wait_ms = wait.parse()?;
            }
            serde_json::to_string(&client.jobs_get(request).await?)?
        }
        _ => return Err(USAGE.into()),
    };
    println!("{result}");
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn main() -> Result<(), &'static str> {
    Err("attaching to the local owner socket requires Linux")
}
