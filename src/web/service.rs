//! Explicit readiness and host-only first pairing for a supervised web owner.
use super::*;
use std::{
    os::{
        linux::net::SocketAddrExt,
        unix::{
            ffi::OsStrExt,
            net::{SocketAddr as UnixAddr, UnixDatagram},
        },
    },
    path::Path,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    time::timeout,
};

pub const RUNTIME_DIR: &str = "abird/aw/web-service";
const WAIT: Duration = Duration::from_secs(3);

fn socket_path() -> Result<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or(Error::Denied(
            "web service requires an absolute XDG_RUNTIME_DIR",
        ))?;
    aw_platform::validate_private_dir(&dir)?;
    Ok(dir.join(RUNTIME_DIR).join("pair.sock"))
}

impl WebLaunch {
    pub fn is_service(&self) -> bool {
        self.notify.is_some()
    }

    /// Connect before doing any work. An ordinary foreground launch never
    /// consults NOTIFY_SOCKET or creates a service endpoint.
    pub fn systemd() -> Result<Self> {
        let address = std::env::var_os("NOTIFY_SOCKET").ok_or(Error::Denied(
            "use aw web service start, not a direct service run",
        ))?;
        let socket = UnixDatagram::unbound()?;
        socket.set_nonblocking(true)?;
        if let Some(name) = address.as_bytes().strip_prefix(b"@") {
            socket.connect_addr(&UnixAddr::from_abstract_name(name)?)?;
        } else if Path::new(&address).is_absolute() {
            socket.connect(address)?;
        } else {
            return Err(Error::Denied("invalid systemd notification socket"));
        }
        Ok(Self {
            notify: Some(socket),
        })
    }
}

pub(super) fn ready(notify: UnixDatagram, app: &AppState, needs_code: bool) -> Result<()> {
    let scheme = if app.0.trust.is_some() {
        "https"
    } else {
        "http"
    };
    let url = format!("{scheme}://{}", app.0.browser.primary.authority);
    let endpoint = if needs_code {
        Some(aw_platform::LocalBoundSocket::bind(&socket_path()?)?)
    } else {
        None
    };
    notify.send(format!("READY=1\nSTATUS=Serving {url}").as_bytes())?;
    if let Some(endpoint) = endpoint {
        eprintln!("Run aw web service pair on this host for a one-use code.");
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = app.0.shutdown.cancelled() => break,
                    incoming = endpoint.listener.accept() => {
                        let Ok((stream, _)) = incoming else { break };
                        let _ = timeout(WAIT, issue(stream, &app, &url)).await;
                        if lock(&app.0.auth).used { break; }
                    }
                }
            }
        });
    }
    Ok(())
}

fn owner() -> Result<u32> {
    aw_platform::effective_uid().ok_or(Error::Denied("web service requires a Unix owner"))
}

// No general RPC surface. Subsequent invitations still require a paired browser.
pub(super) async fn issue(mut stream: UnixStream, app: &AppState, url: &str) -> Result<()> {
    if stream.peer_cred()?.uid() != owner()? || stream.read_u8().await? != b'P' {
        return Ok(());
    }
    let code = random_token()?;
    {
        let mut auth = lock(&app.0.auth);
        if auth.used || app.0.shutdown.is_cancelled() {
            return Ok(());
        }
        auth.pairing_hash = hash(code.as_bytes());
        auth.pairing_expires = Instant::now() + PAIR_TTL;
    }
    stream
        .write_all(format!("{url}\n{code}").as_bytes())
        .await?;
    Ok(())
}

/// Request a new one-use code without putting it in the unit, journal or a file.
pub async fn pairing_code() -> Result<(String, String)> {
    let path = socket_path()?;
    let uid = owner()?;
    let unavailable = || {
        Error::Denied("service is not waiting for first pairing; check aw web service status, or invite from an existing browser")
    };
    let before = aw_platform::local_ipc_socket_identity(&path, uid).map_err(|_| unavailable())?;
    timeout(WAIT, async {
        let mut stream = UnixStream::connect(&path).await?;
        if stream.peer_cred()?.uid() != uid
            || aw_platform::local_ipc_socket_identity(&path, uid)? != before
        {
            return Err(unavailable());
        }
        stream.write_u8(b'P').await?;
        let mut reply = String::new();
        stream.take(4096).read_to_string(&mut reply).await?;
        let (url, code) = reply.split_once('\n').ok_or_else(unavailable)?;
        if !valid_token(code)
            || url.chars().any(char::is_control)
            || !(url.starts_with("https://") || url.starts_with("http://"))
        {
            return Err(unavailable());
        }
        Ok((url.to_owned(), code.to_owned()))
    })
    .await
    .map_err(|_| Error::Unavailable("web service pairing timed out"))?
}
