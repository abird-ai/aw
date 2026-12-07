//! Observe one saved Turn on its original Linux owner, optionally comparing a previous version.
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use aw_client::{
        contracts::{AgentRef, GetJobRequest, JobVersion, TurnRef},
        Client,
    };

    const USAGE: &str = "observe_turn SOCKET TURN_REF [AFTER [WAIT_MS]]";
    let mut args = std::env::args_os().skip(1);
    let socket = std::path::PathBuf::from(args.next().ok_or(USAGE)?);
    let turn = TurnRef::new(args.next().ok_or(USAGE)?.to_str().ok_or(USAGE)?)?;
    let origin = AgentRef::new(turn.agent_ref())?;
    let mut request = GetJobRequest::from(turn);
    if let Some(after) = args.next() {
        request.after = Some(JobVersion::new(after.to_str().ok_or(USAGE)?)?);
    }
    if let Some(wait) = args.next() {
        request.wait_ms = wait.to_str().ok_or(USAGE)?.parse()?;
    }
    if args.next().is_some() {
        return Err(USAGE.into());
    }

    let mut client = Client::connect(&socket)
        .await?
        .into_control(&origin)
        .await?;
    if !client.supports_turn_observation() {
        return Err("owner does not export Turn observation on this attachment".into());
    }
    let snapshot = client.jobs_get(request).await?;
    println!("{}", serde_json::to_string(&snapshot)?);
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn main() -> Result<(), &'static str> {
    Err("attaching to the local owner socket requires Linux")
}
