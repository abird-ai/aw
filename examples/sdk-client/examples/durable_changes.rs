//! Manage a directory watch or drain its changes into a local invalidation queue.
//! Each dirty path carries the checkpoint that last dirtied it. "." requests a full scan.
use aw_client::{
    contracts::{
        events::{
            EventCheckpoint, EventData, EventFact, EventReadResult, ReadAfter, ReadEventsRequest,
        },
        sources::{ChangeStream, FileChange, FileChanges, SourceCondition},
        AgentRef, OperationKey, OperationRef, OperationView,
    },
    StdioClient,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use std::{ffi::OsString, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const FOLLOW_WAIT_MS: u32 = 15_000;
const USAGE: &str = "durable_changes --register SOCKET TURN WATCH-KEY DIRECTORY\n\
    durable_changes --delivery SOCKET ORIGIN WATCH-KEY enable|once|disable OPERATION-KEY\n\
    durable_changes --status SOCKET SOURCE-REF [AFTER]\n\
    durable_changes --cancel SOCKET SOURCE-REF CANCEL-KEY\n\
    durable_changes [--follow] [--resync-expired] STATE.sqlite HOST-CALLER ORIGIN WATCH-KEY -- PROGRAM [ARG ...]";

fn string(arg: Option<OsString>) -> Result<String> {
    arg.and_then(|value| value.into_string().ok())
        .ok_or_else(|| USAGE.into())
}

#[cfg(target_os = "linux")]
async fn register(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    use aw_client::contracts::{
        sources::{FileChangeKind, WatchFileRequest},
        TurnRef,
    };
    let socket = args.next().ok_or(USAGE)?;
    let turn = TurnRef::new(string(args.next())?)?;
    let origin = AgentRef::new(turn.agent_ref())?;
    let key = OperationKey::new(string(args.next())?)?;
    let mut watch = FileChanges::new(
        string(args.next())?,
        [
            FileChangeKind::Create,
            FileChangeKind::Modify,
            FileChangeKind::Remove,
            FileChangeKind::Rename,
        ],
    );
    if args.next().is_some() {
        return Err(USAGE.into());
    }
    watch.recursive = true;
    let owner = aw_client::Client::connect(Path::new(&socket)).await?;
    let mut client = owner.into_control(&origin).await?;
    let registration = client
        .fs_watch(key, WatchFileRequest::new(turn, watch))
        .await?;
    println!("{}", serde_json::to_string(&registration)?);
    Ok(())
}

#[cfg(target_os = "linux")]
async fn configure_delivery(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    use aw_client::contracts::events::SubscribeEventsRequest;

    let socket = args.next().ok_or(USAGE)?;
    let origin = AgentRef::new(string(args.next())?)?;
    let watch_key = OperationKey::new(string(args.next())?)?;
    let (enabled, once) = match string(args.next())?.as_str() {
        "enable" => (true, false),
        "once" => (true, true),
        "disable" => (false, false),
        _ => return Err(USAGE.into()),
    };
    let key = OperationKey::new(string(args.next())?)?;
    if args.next().is_some() {
        return Err(USAGE.into());
    }
    let owner = aw_client::Client::connect(Path::new(&socket)).await?;
    let mut client = owner.into_control(&origin).await?;
    let operation = client.operation_ref(&watch_key);
    let (_, stream) = selected_watch(&mut client, &operation).await?;
    let request = SubscribeEventsRequest {
        recipient_ref: origin,
        subject: stream.subject.into(),
        enabled,
        once,
    };
    let receipt = client.events_subscribe(key, request).await?;
    println!("{}", serde_json::to_string(&receipt)?);
    Ok(())
}

#[cfg(target_os = "linux")]
async fn lifecycle(cancel: bool, mut args: impl Iterator<Item = OsString>) -> Result<()> {
    use aw_client::contracts::{
        CancelJobRequest, GetJobRequest, JobVersion, SourceJobRef, TurnRef,
    };

    let socket = args.next().ok_or(USAGE)?;
    let source = SourceJobRef::new(string(args.next())?)?;
    let turn = TurnRef::new(source.parent_turn_ref())?;
    let origin = AgentRef::new(turn.agent_ref())?;
    let parameter = args.next().map(|arg| string(Some(arg))).transpose()?;
    if args.next().is_some() || (cancel && parameter.is_none()) {
        return Err(USAGE.into());
    }
    let owner = aw_client::Client::connect(Path::new(&socket)).await?;
    let mut client = owner.into_control(&origin).await?;
    let json = if cancel {
        let key = OperationKey::new(parameter.ok_or(USAGE)?)?;
        let request = CancelJobRequest {
            target: source.into(),
            expected_revision: None,
        };
        serde_json::to_string(&client.jobs_cancel(key, request).await?)?
    } else {
        let mut request = GetJobRequest::from(source);
        request.after = parameter.map(JobVersion::new).transpose()?;
        serde_json::to_string(&client.jobs_get(request).await?)?
    };
    println!("{json}");
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1).peekable();
    if args.next_if(|arg| arg == "--register").is_some() {
        #[cfg(target_os = "linux")]
        return register(args).await;
        #[cfg(not(target_os = "linux"))]
        return Err("registering on a local owner socket requires Linux".into());
    }
    if args.next_if(|arg| arg == "--delivery").is_some() {
        #[cfg(target_os = "linux")]
        return configure_delivery(args).await;
        #[cfg(not(target_os = "linux"))]
        return Err("configuring delivery on a local owner socket requires Linux".into());
    }
    if let Some(action) = args.next_if(|arg| arg == "--status" || arg == "--cancel") {
        #[cfg(target_os = "linux")]
        return lifecycle(action == "--cancel", args).await;
        #[cfg(not(target_os = "linux"))]
        return Err(format!(
            "{} on a local owner socket requires Linux",
            action.to_string_lossy()
        )
        .into());
    }
    let (mut follow, mut resync_expired) = (false, false);
    while let Some(flag) = args.peek().and_then(|arg| arg.to_str()) {
        match flag {
            "--follow" => follow = true,
            "--resync-expired" => resync_expired = true,
            _ => break,
        }
        args.next();
    }
    let state = args.next().ok_or(USAGE)?;
    let identity = string(args.next())?;
    let origin = AgentRef::new(string(args.next())?)?;
    let key = OperationKey::new(string(args.next())?)?;
    if identity.is_empty() || args.next().as_deref() != Some("--".as_ref()) {
        return Err(USAGE.into());
    }
    let mut command = Command::new(args.next().ok_or(USAGE)?);
    #[cfg(unix)]
    if follow {
        // Let the parent handle terminal Ctrl-C and close the transport first.
        command.process_group(0);
    }
    let mut bridge = command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = bridge.stdout.take().ok_or("missing bridge stdout")?;
    let stdin = bridge.stdin.take().ok_or("missing bridge stdin")?;
    let consume = async move {
        let mut client = StdioClient::attach_to(stdout, stdin, &origin).await?;
        consume(
            &mut client,
            Path::new(&state),
            &identity,
            &key,
            resync_expired,
            follow,
        )
        .await
    };
    let (interrupted, result) = tokio::select! {
        biased;
        signal = tokio::signal::ctrl_c(), if follow => (true, signal.map(|()| "stopped following").map_err(Into::into)),
        result = consume => (false, result),
    };
    // Cancelling the read drops both pipes. Give the bridge time to shut down,
    // then reap only the process this invocation started.
    let mut grace = Duration::from_secs(3);
    if interrupted {
        // An ordered bridge may finish its current long poll before reading EOF.
        grace += Duration::from_millis(u64::from(FOLLOW_WAIT_MS));
    }
    let status = match tokio::time::timeout(grace, bridge.wait()).await {
        Ok(status) => status?,
        Err(_) => {
            bridge.start_kill()?;
            tokio::time::timeout(Duration::from_secs(3), bridge.wait()).await??;
            result?;
            return Err("stdio bridge did not exit after EOF and was terminated; the last committed checkpoint is available".into());
        }
    };
    let outcome = result?;
    if !status.success() && !interrupted {
        return Err(
            "bridge exited unsuccessfully; rerun with the same database to inspect progress".into(),
        );
    }
    println!("{outcome}");
    Ok(())
}

async fn selected_watch<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    client: &mut StdioClient<R, W>,
    operation: &OperationRef,
) -> Result<(FileChanges, ChangeStream)> {
    let receipt = client
        .operation_receipt(operation)
        .await?
        .and_then(|receipt| receipt.value);
    let Some(OperationView::FsWatch(registration)) = receipt else {
        return Err("original fs.watch receipt unavailable; verify the connection, origin and registration key".into());
    };
    let (SourceCondition::Changes(watch), Some(stream)) =
        (registration.condition, registration.stream)
    else {
        return Err("the original operation must register a directory change stream".into());
    };
    Ok((watch, stream))
}

async fn consume<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    client: &mut StdioClient<R, W>,
    state: &Path,
    identity: &str,
    key: &OperationKey,
    resync_expired: bool,
    follow: bool,
) -> Result<&'static str> {
    let operation = client.operation_ref(key);
    let (watch, stream) = selected_watch(client, &operation).await?;
    let mut db = Connection::open(state)?;
    let mut previous = load_checkpoint(&mut db, identity, &operation, &watch, &stream)?;
    loop {
        let mut request = ReadEventsRequest::new(
            stream.subject.clone().into(),
            ReadAfter::Checkpoint(previous.clone()),
        );
        // Retained matching Events are returned immediately. Wait only at the head.
        if follow {
            request.wait_ms = FOLLOW_WAIT_MS;
        }
        let (next, events, rescan) = read_page(client, request, resync_expired).await?;
        if !apply(&mut db, &previous, &next, &events, rescan, &watch)? {
            if !follow {
                return Ok("another consumer advanced this watch; rerun to read from its committed checkpoint");
            }
            previous = load_checkpoint(&mut db, identity, &operation, &watch, &stream)?;
            continue;
        }
        if !follow {
            return Ok(if rescan {
                "full scan queued at the new checkpoint"
            } else if events.is_empty() {
                "no matching changes on this page"
            } else {
                "page committed; aw_dirty contains pending reconciliation work"
            });
        }
        previous = next;
    }
}

async fn read_page<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    client: &mut StdioClient<R, W>,
    mut request: ReadEventsRequest,
    resync_expired: bool,
) -> Result<(EventCheckpoint, Vec<EventFact>, bool)> {
    Ok(match client.events_read(request.clone()).await? {
        EventReadResult::Page { next, events } => (next, events, false),
        EventReadResult::AuthorizationUnavailable {} => return Err("watch details unavailable; restore the original read grant and retry".into()),
        EventReadResult::CheckpointStale {} => return Err("checkpoint stale; verify the original host, caller, origin and watcher before considering a new scan".into()),
        EventReadResult::CheckpointExpired {} if resync_expired => {
            request.after = ReadAfter::Now;
            request.wait_ms = 0;
            let EventReadResult::Page { next, .. } = client.events_read(request).await? else {
                return Err("could not capture a new checkpoint for the original stream".into());
            };
            (next, vec![], true)
        }
        EventReadResult::CheckpointExpired {} => return Err("retained history expired; rerun with --resync-expired to queue a full scan from a fresh checkpoint".into()),
    })
}

fn load_checkpoint(
    db: &mut Connection,
    identity: &str,
    operation: &OperationRef,
    watch: &FileChanges,
    stream: &ChangeStream,
) -> Result<EventCheckpoint> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS aw_watch (
           id INTEGER PRIMARY KEY CHECK(id=1), host_caller TEXT NOT NULL, origin TEXT NOT NULL,
           watch_key TEXT NOT NULL, subject TEXT NOT NULL, directory TEXT NOT NULL,
           recursive INTEGER NOT NULL, kinds TEXT NOT NULL, registered_after TEXT NOT NULL, checkpoint TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS aw_dirty (path TEXT PRIMARY KEY NOT NULL, at_checkpoint TEXT NOT NULL);"
    )?;
    let kinds = serde_json::to_string(&watch.on)?;
    let scope = params![
        identity,
        operation.origin_agent_ref.as_str(),
        operation.operation_key.as_str(),
        stream.subject.as_str(),
        watch.path,
        watch.recursive,
        kinds,
        stream.after.as_str()
    ];
    if tx.execute(
        "INSERT INTO aw_watch (id,host_caller,origin,watch_key,subject,directory,recursive,kinds,registered_after,checkpoint)
         VALUES(1,?1,?2,?3,?4,?5,?6,?7,?8,?8) ON CONFLICT(id) DO NOTHING", scope,
    )? == 1 {
        tx.execute("INSERT INTO aw_dirty VALUES('.', ?1)", [stream.after.as_str()])?;
    }
    let saved: String = tx.query_row(
        "SELECT checkpoint FROM aw_watch WHERE id=1 AND
         (host_caller,origin,watch_key,subject,directory,recursive,kinds,registered_after)=(?1,?2,?3,?4,?5,?6,?7,?8)",
        scope, |row| row.get(0),
    ).optional()?.ok_or("database belongs to a different host, caller or watch; use its original connection")?;
    let saved = EventCheckpoint::try_from(saved)?;
    tx.commit()?;
    Ok(saved)
}

fn apply(
    db: &mut Connection,
    previous: &EventCheckpoint,
    next: &EventCheckpoint,
    events: &[EventFact],
    rescan: bool,
    watch: &FileChanges,
) -> Result<bool> {
    if previous == next {
        if !events.is_empty() || rescan {
            return Err("owner returned work without advancing the checkpoint".into());
        }
        return Ok(true);
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if tx.execute(
        "UPDATE aw_watch SET checkpoint=?1 WHERE id=1 AND checkpoint=?2",
        [next.as_str(), previous.as_str()],
    )? != 1
    {
        return Ok(false);
    }
    {
        let mut dirty = tx.prepare(
            "INSERT INTO aw_dirty (path,at_checkpoint) VALUES(?1,?2)
             ON CONFLICT(path) DO UPDATE SET at_checkpoint=excluded.at_checkpoint",
        )?;
        let mut mark = |path: &str| dirty.execute([path, next.as_str()]);
        if rescan {
            mark(".")?;
        }
        for event in events {
            let Some(EventData::FileChange(change)) = &event.data else {
                return Err(
                    "missing or unsupported file change; retaining the previous checkpoint".into(),
                );
            };
            if !watch.includes(change) {
                return Err("event disagrees with the registered directory watch".into());
            }
            match change {
                FileChange::Create { path }
                | FileChange::Modify { path }
                | FileChange::Remove { path } => {
                    mark(path)?;
                }
                FileChange::Rename { from, to } => {
                    mark(from)?;
                    mark(to)?;
                }
                FileChange::RescanRequired {} => {
                    mark(".")?;
                }
            }
        }
    }
    tx.commit()?;
    Ok(true)
}

#[cfg(test)]
#[path = "durable_changes/tests.rs"]
mod tests;
