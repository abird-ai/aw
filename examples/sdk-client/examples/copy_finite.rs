//! Copy one finite node stream page at a time. The application owns the SQLite byte sink.
use aw_client::{
    contracts::{
        job_contracts::payload::MAX_STREAM_BYTES, AckBoundary, AckNodeRequest, AckReceipt,
        AgentRef, Disposition, FiniteRef, Method, OperationKey, OperationReceipt, OperationView,
        ReadStreamRequest, Stream,
    },
    StdioClient,
};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use std::{ffi::OsString, io::Write, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const USAGE: &str = "copy_finite [--pages N | --retry-ack] STATE.sqlite HOST-CALLER ORIGIN NODE stdout|stderr|result (--socket PATH | -- PROGRAM [ARG ...])\ncopy_finite --export STATE.sqlite";

#[derive(Clone, Copy)]
enum Mode {
    Copy(u32),
    RetryAck,
}

struct Scope {
    host_caller: String,
    origin: AgentRef,
    node: FiniteRef,
    stream: Stream,
}

impl Scope {
    fn ack(&self, through: u64) -> AckNodeRequest {
        AckNodeRequest {
            node: self.node.clone(),
            boundary: AckBoundary::Through {
                stream: self.stream,
                through: through.into(),
            },
        }
    }
}

struct Checkpoint {
    copied: u64,
    ack_key: Option<OperationKey>,
    finished: bool,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1).peekable();
    if args.peek().and_then(|s| s.to_str()) == Some("--export") {
        args.next();
        let path = args.next().ok_or(USAGE)?;
        if args.next().is_some() {
            return Err(USAGE.into());
        }
        return export(Path::new(&path));
    }
    let mode = if args.next_if(|s| s == "--retry-ack").is_some() {
        Mode::RetryAck
    } else if args.next_if(|s| s == "--pages").is_some() {
        let pages = args
            .next()
            .and_then(|s| s.to_str()?.parse::<std::num::NonZeroU32>().ok())
            .ok_or("--pages requires a positive page count")?;
        Mode::Copy(pages.get())
    } else {
        Mode::Copy(1)
    };
    let state = args.next().ok_or(USAGE)?;
    if state.is_empty() || state == ":memory:" {
        return Err("choose a durable SQLite file for the copy".into());
    }
    let string = |arg: Option<OsString>| arg.and_then(|s| s.into_string().ok()).ok_or(USAGE);
    let host_caller = string(args.next())?;
    let origin = AgentRef::new(string(args.next())?)?;
    let node = FiniteRef::try_from(string(args.next())?)?;
    let stream_name = string(args.next())?;
    let stream = match stream_name.as_str() {
        "stdout" => Stream::Stdout,
        "stderr" => Stream::Stderr,
        "result" => Stream::Result,
        _ => return Err(USAGE.into()),
    };
    if host_caller.is_empty() {
        return Err(USAGE.into());
    }
    if !node.is_node() || node.agent_ref() != origin.as_str() {
        return Err("select an exact finite node belonging to the attached origin".into());
    }
    let scope = Scope {
        host_caller,
        origin,
        node,
        stream,
    };
    let transport = args.next().ok_or(USAGE)?;
    if transport == "--socket" {
        #[cfg(target_os = "linux")]
        {
            let socket = args.next().ok_or(USAGE)?;
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let client = aw_client::Client::connect(Path::new(&socket))
                .await?
                .into_control(&scope.origin)
                .await?;
            return copy(client, Path::new(&state), &scope, &stream_name, mode).await;
        }
        #[cfg(not(target_os = "linux"))]
        return Err("local owner sockets require Linux".into());
    }
    if transport != "--" {
        return Err(USAGE.into());
    }
    let mut bridge = Command::new(args.next().ok_or(USAGE)?)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()?;
    let reader = bridge.stdout.take().ok_or("missing bridge stdout")?;
    let writer = bridge.stdin.take().ok_or("missing bridge stdin")?;
    let outcome = async {
        let client = StdioClient::attach_to(reader, writer, &scope.origin).await?;
        copy(client, Path::new(&state), &scope, &stream_name, mode).await
    }
    .await;
    let status = match tokio::time::timeout(Duration::from_secs(3), bridge.wait()).await {
        Ok(status) => status?,
        Err(_) => {
            bridge.kill().await?;
            outcome?;
            return Err("bridge did not exit after EOF".into());
        }
    };
    outcome?;
    if !status.success() {
        return Err("bridge exited unsuccessfully; inspect the saved checkpoint".into());
    }
    Ok(())
}

fn load(db: &mut Connection, scope: &Scope, stream_name: &str) -> Result<Checkpoint> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let identity = [
        scope.host_caller.as_str(),
        scope.origin.as_str(),
        scope.node.as_str(),
        stream_name,
    ];
    if !tx.table_exists(None, "aw_copy")? {
        if tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |row| {
            row.get::<_, bool>(0)
        })? {
            return Err("choose a new database for this copy".into());
        }
        tx.execute_batch(
            "CREATE TABLE aw_copy (
               id INTEGER PRIMARY KEY CHECK(id=1), host_caller TEXT NOT NULL, origin TEXT NOT NULL,
               node TEXT NOT NULL, stream TEXT NOT NULL, copied INTEGER NOT NULL DEFAULT 0,
               ack_key TEXT, finished INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE aw_copy_chunk (start INTEGER PRIMARY KEY, bytes BLOB NOT NULL);",
        )?;
        tx.execute(
            "INSERT INTO aw_copy (id,host_caller,origin,node,stream) VALUES(1,?1,?2,?3,?4)",
            identity,
        )?;
    }
    let (copied, key, finished): (u64, Option<String>, bool) = tx
        .query_row(
            "SELECT copied,ack_key,finished FROM aw_copy WHERE id=1 AND
         (host_caller,origin,node,stream)=(?1,?2,?3,?4)",
            identity,
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .ok_or("copy database belongs to a different host, caller, origin, node or stream")?;
    tx.commit()?;
    Ok(Checkpoint {
        copied,
        ack_key: key.map(OperationKey::new).transpose()?,
        finished,
    })
}

async fn copy<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    mut client: StdioClient<R, W>,
    state: &Path,
    scope: &Scope,
    stream_name: &str,
    mode: Mode,
) -> Result<()> {
    let mut db = Connection::open_with_flags(
        state,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
    )?;
    db.pragma_update(None, "synchronous", "FULL")?;
    let saved = load(&mut db, scope, stream_name)?;
    // Resolve the previous ACK at its owner before advancing, even for a completed copy.
    if let Some(key) = &saved.ack_key {
        let request = scope.ack(saved.copied);
        let receipt = match client.operation(key).await?.operation {
            Some(OperationView::JobsAck(receipt)) => *receipt,
            Some(_) => return Err("saved operation key identifies a different operation".into()),
            None if matches!(mode, Mode::RetryAck) => client.jobs_ack(key.clone(), request.clone()).await?,
            None => return Err(format!("ACK {} through {} unavailable; verify original host and caller before an explicit --retry-ack", key.as_str(), saved.copied).into()),
        };
        applied(&receipt, key, &request)?;
        eprintln!(
            "confirmed ACK {} through byte {}",
            key.as_str(),
            saved.copied
        );
    } else if matches!(mode, Mode::RetryAck) {
        return Err("no saved ACK to retry".into());
    }
    if saved.finished {
        eprintln!("copy complete: {} bytes", saved.copied);
        return Ok(());
    }
    let Mode::Copy(pages) = mode else {
        return Ok(());
    };
    let caps = &client.description().capabilities;
    if !client.supports_binary_read()
        || !caps.supports(Method::JobsAck)
        || !caps.supports(Method::OperationsGet)
    {
        return Err(
            "copy requires binary jobs.read, jobs.ack and operations.get on the original owner"
                .into(),
        );
    }
    let mut offset = saved.copied;
    for _ in 0..pages {
        let page = client
            .jobs_read_binary_for_ack(ReadStreamRequest {
                target: scope.node.clone(),
                view: scope.stream,
                offset: offset.into(),
                limit: MAX_STREAM_BYTES as u16,
            })
            .await?;
        if page.truncated {
            return Err(
                "finite output was truncated; retained prefix cannot complete this copy".into(),
            );
        }
        let finished = page.writer_finished && page.next_offset.is_none();
        let through = offset + page.bytes.len() as u64;
        if let Some(key) = record_page(&mut db, offset, &page.bytes, finished)? {
            // A broken pipe here leaves the durable bytes and their exact ACK key together.
            let request = scope.ack(through);
            let receipt = client.jobs_ack(key.clone(), request.clone()).await?;
            applied(&receipt, &key, &request)?;
        }
        offset = through;
        if finished {
            eprintln!("copy complete: {offset} bytes");
            return Ok(());
        }
        if page.next_offset.is_none() {
            eprintln!("copied {offset} bytes; writer still open, rerun for more output");
            return Ok(());
        }
    }
    eprintln!("copied {offset} bytes; rerun for the next page");
    Ok(())
}

/// Commit the bytes, cursor and exact ACK intent together, before contacting the owner.
fn record_page(
    db: &mut Connection,
    start: u64,
    bytes: &[u8],
    finished: bool,
) -> Result<Option<OperationKey>> {
    if bytes.is_empty() && !finished {
        return Ok(None);
    }
    let key = if bytes.is_empty() {
        None
    } else {
        Some(OperationKey::new(aw_client::request_id()?)?)
    };
    let through = start + bytes.len() as u64;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if tx.execute(
        "UPDATE aw_copy SET copied=?1, ack_key=coalesce(?2,ack_key), finished=?3 WHERE copied=?4 AND finished=0",
        params![through, key.as_ref().map(OperationKey::as_str), finished, start],
    )? != 1 {
        return Err("another invocation advanced this stream; resume its checkpoint".into());
    }
    if key.is_some() {
        tx.execute(
            "INSERT INTO aw_copy_chunk(start,bytes) VALUES(?1,?2)",
            params![start, bytes],
        )?;
    }
    tx.commit()?;
    Ok(key)
}

fn applied(
    receipt: &OperationReceipt<AckReceipt>,
    key: &OperationKey,
    request: &AckNodeRequest,
) -> Result<()> {
    if receipt.disposition != Disposition::Applied {
        return Err(format!(
            "ACK {} is {:?}; checkpoint retained",
            key.as_str(),
            receipt.disposition
        )
        .into());
    }
    let value = receipt
        .value
        .as_ref()
        .ok_or("applied ACK lacks its original result")?;
    if value.target != request.node || value.boundary != request.boundary {
        return Err("ACK receipt differs from saved node, stream or boundary".into());
    }
    Ok(())
}

fn export(path: &Path) -> Result<()> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let (length, finished): (u64, bool) =
        db.query_row("SELECT copied,finished FROM aw_copy WHERE id=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    if !finished {
        return Err("copy incomplete; resume it before exporting".into());
    }
    let mut query = db.prepare("SELECT start,bytes FROM aw_copy_chunk ORDER BY start")?;
    let mut rows = query.query([])?;
    let mut out = std::io::stdout().lock();
    let mut cursor = 0;
    while let Some(row) = rows.next()? {
        let start: u64 = row.get(0)?;
        let bytes = row.get_ref(1)?.as_blob()?;
        if start != cursor || bytes.is_empty() || bytes.len() > MAX_STREAM_BYTES {
            return Err("inconsistent local copy".into());
        }
        out.write_all(bytes)?;
        cursor += bytes.len() as u64;
    }
    if cursor != length {
        return Err("local copy differs from its saved length".into());
    }
    out.flush()?;
    Ok(())
}
