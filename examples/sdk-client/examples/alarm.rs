//! Register a one-shot clock alarm and resume observation using its saved operation key.
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use aw_client::{
        contracts::{
            sources::AlarmRequest, AgentRef, DecimalU64, GetJobRequest, JobVersion, OperationKey,
            OperationView, TurnRef,
        },
        Client,
    };
    use std::{ffi::OsStr, path::Path};

    const USAGE: &str =
        "alarm register SOCKET TURN KEY UTC-MILLIS\nalarm status SOCKET ORIGIN KEY [AFTER]";
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let [action, socket, scope, key, rest @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    fn text(arg: &OsStr) -> Result<&str, &'static str> {
        arg.to_str().ok_or(USAGE)
    }
    let key = OperationKey::new(text(key)?)?;
    let owner = Client::connect(Path::new(socket)).await?;
    match (action.to_str(), rest) {
        (Some("register"), [millis]) => {
            let turn = TurnRef::new(text(scope)?)?;
            let origin = AgentRef::new(turn.agent_ref())?;
            let mut client = owner.into_control(&origin).await?;
            let alarm = AlarmRequest {
                turn,
                at: DecimalU64::new(text(millis)?.parse()?),
                wake: false,
            };
            println!(
                "{}",
                serde_json::to_string(&client.alarm(key, alarm).await?)?
            );
        }
        (Some("status"), [] | [_]) => {
            let origin = AgentRef::new(text(scope)?)?;
            let mut client = owner.into_control(&origin).await?;
            let operation = client.operation_ref(&key);
            let receipt = client.operation_receipt(&operation).await?;
            let Some(OperationView::Alarm(alarm)) = receipt.and_then(|receipt| receipt.value)
            else {
                return Err(
                    "original alarm receipt unavailable for this owner, origin and key".into(),
                );
            };
            let mut request = GetJobRequest::from(alarm.reference()?);
            if let [after] = rest {
                request.after = Some(JobVersion::new(text(after)?)?);
                request.wait_ms = 15_000;
            }
            println!(
                "{}",
                serde_json::to_string(&client.jobs_get(request).await?)?
            );
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn main() -> Result<(), &'static str> {
    Err("attaching to the local owner socket requires Linux")
}
