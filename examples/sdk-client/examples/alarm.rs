//! Register, observe and cancel a clock alarm using the original owner's saved operation keys.
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use aw_client::{
        contracts::{
            sources::AlarmRequest, AgentRef, CancelJobRequest, DecimalU64, GetJobRequest,
            JobVersion, OperationKey, OperationView, TurnRef,
        },
        Client,
    };
    use std::{ffi::OsStr, path::Path};

    const USAGE: &str = "alarm register SOCKET TURN ALARM-KEY UTC-MILLIS\n\
        alarm status SOCKET ORIGIN ALARM-KEY [AFTER]\n\
        alarm cancel SOCKET ORIGIN ALARM-KEY CANCEL-KEY [EXPECTED-REVISION]\n\
        alarm cancel-receipt SOCKET ORIGIN CANCEL-KEY";
    fn text(arg: &OsStr) -> Result<&str, &'static str> {
        arg.to_str().ok_or(USAGE)
    }
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let [action, socket, scope, key, rest @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let action = text(action)?;
    let key = OperationKey::new(text(key)?)?;
    let owner = Client::connect(Path::new(socket)).await?;
    if action == "register" {
        let [millis] = rest else {
            return Err(USAGE.into());
        };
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
        return Ok(());
    }

    let origin = AgentRef::new(text(scope)?)?;
    let mut client = owner.into_control(&origin).await?;
    let operation = client.operation_ref(&key);
    let original = client
        .operation_receipt(&operation)
        .await?
        .and_then(|r| r.value);
    if action == "cancel-receipt" && rest.is_empty() {
        let Some(OperationView::JobsCancel(receipt)) = original else {
            return Err(
                "original jobs.cancel receipt unavailable for this owner, origin and key".into(),
            );
        };
        println!("{}", serde_json::to_string(&receipt)?);
        return Ok(());
    }
    let Some(OperationView::Alarm(alarm)) = original else {
        return Err("original alarm receipt unavailable for this owner, origin and key".into());
    };
    let job = alarm.reference()?;
    let output = match (action, rest) {
        ("status", [] | [_]) => {
            let mut request = GetJobRequest::from(job);
            if let [after] = rest {
                request.after = Some(JobVersion::new(text(after)?)?);
                request.wait_ms = 15_000;
            }
            serde_json::to_string(&client.jobs_get(request).await?)?
        }
        ("cancel", [key] | [key, _]) => {
            if !client.supports_alarm_cancel() {
                return Err("owner does not export alarm cancellation on this attachment".into());
            }
            let expected_revision = match rest.get(1) {
                Some(revision) => Some(DecimalU64::new(text(revision)?.parse()?)),
                None => None,
            };
            let request = CancelJobRequest {
                target: job.into(),
                expected_revision,
            };
            let cancel_key = OperationKey::new(text(key)?)?;
            serde_json::to_string(&client.jobs_cancel(cancel_key, request).await?)?
        }
        _ => return Err(USAGE.into()),
    };
    println!("{output}");
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn main() -> Result<(), &'static str> {
    Err("attaching to the local owner socket requires Linux")
}
