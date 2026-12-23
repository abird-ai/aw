//! Explicitly paired owner browsers on one HTTPS origin.
//! The Store's owner lock serializes startups. The Auth mutex serializes
//! pairing and revocation; neither succeeds before the private write commits.
use super::*;
use futures_util::{future::BoxFuture, stream::FuturesUnordered, StreamExt};
use std::{
    io::Read,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio_rustls::{
    rustls::{
        self,
        pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer},
    },
    TlsAcceptor,
};

pub(super) const TTL: u64 = 30 * 24 * 60 * 60; // Absolute, never renewed.

pub(super) fn now() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| Error::Denied("invalid clock for browser trust"))
}

pub(super) fn remaining(issued: u64, current: u64) -> Option<Duration> {
    let age = current.checked_sub(issued)?;
    (age < TTL).then(|| Duration::from_secs(TTL - age))
}

pub(super) mod devices;

pub(super) struct Trust {
    path: PathBuf,
    scope: [u8; 32],
}

impl Trust {
    fn for_owner(
        local: &LocalWebOptions,
        workspace: Option<&WorkspaceOptions>,
        authority: &str,
    ) -> Result<Self> {
        let required = Error::Denied("trusted web requires a durable SQLite owner");
        let store = local.store.as_ref().ok_or(required)?;
        let directory = store
            .directory()
            .ok_or(Error::Denied("trusted web requires private owner state"))?;
        aw_platform::validate_private_dir(directory)?;
        let uid = local
            .context
            .effective_uid
            .ok_or(Error::Denied("trusted web requires a Unix owner"))?;
        if Some(uid) != aw_platform::effective_uid() {
            return Err(Error::Denied("trusted web requires the current Unix owner"));
        }
        let tools = &local.tools;
        #[cfg(feature = "surfaces")]
        let surfaces = workspace.map(|w| (&w.root, &w.git, &w.bash, w.allow_terminals, &w.sites));
        #[cfg(not(feature = "surfaces"))]
        let surfaces = workspace.is_some();
        // Account settings are editable by this owner. Bind the grant to the
        // owner and launch scope, not a snapshot of the editable profiles.
        let scope = serde_json::to_vec(&(
            "aw-trusted-https-v1",
            authority,
            uid,
            directory,
            store.owner_incarnation()?,
            &local.config_path,
            &local.context.working_directory,
            &local.domain_selector,
            &local.workspace_selector,
            surfaces,
            (
                tools.root.canonicalize()?,
                tools.mode,
                &tools.selected_tools,
                &tools.execution_site,
                &tools.bash,
                tools.process_input,
                tools.require_write_approval,
                tools.require_bash_approval,
            ),
        ))
        .map_err(|_| Error::Config("cannot identify trusted owner scope".into()))?;
        Ok(Self {
            path: directory.join("trusted-browser-v1.json"),
            scope: hash(&scope),
        })
    }

    pub(super) fn forget(&self) -> Result<()> {
        aw_platform::atomic_write_user_metadata(&self.path, b"null\n")?;
        Ok(())
    }
}

type TlsStream = tokio_rustls::server::TlsStream<tokio::net::TcpStream>;

struct Listener {
    tcp: TcpListener,
    tls: TlsAcceptor,
    pending: FuturesUnordered<BoxFuture<'static, Option<(TlsStream, SocketAddr)>>>,
}

impl axum::serve::Listener for Listener {
    type Io = TlsStream;
    type Addr = SocketAddr;

    fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.tcp.local_addr()
    }

    async fn accept(&mut self) -> (TlsStream, SocketAddr) {
        // A slow handshake must not serialize the whole listener.
        loop {
            tokio::select! {
                Some(ready) = self.pending.next(), if !self.pending.is_empty() => {
                    if let Some(pair) = ready { return pair; }
                }
                (socket, addr) = axum::serve::Listener::accept(&mut self.tcp), if self.pending.len() < 32 => {
                    let handshake = self.tls.accept(socket);
                    self.pending.push(async move {
                        let stream = tokio::time::timeout(Duration::from_secs(5), handshake).await.ok()?.ok()?;
                        Some((stream, addr))
                    }.boxed());
                }
            }
        }
    }
}

impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_, Listener>>
    for WebDestination
{
    fn connect_info(stream: axum::serve::IncomingStream<'_, Listener>) -> Self {
        stream
            .io()
            .get_ref()
            .0
            .local_addr()
            .map(Self::new)
            .unwrap_or_default()
    }
}

pub(super) fn application(
    agent: Agent,
    persistence: Option<PersistentSession>,
    options: Option<WorkspaceOptions>,
    local: LocalWebOptions,
    address: SocketAddr,
    origin: Option<&str>,
    reset: bool,
) -> Result<(Router, AppState, String)> {
    let browser = BrowserOrigins::trusted(address, origin)?;
    let trust = Trust::for_owner(&local, options.as_ref(), &browser.primary.authority)?;
    let code = random_token()?;
    let (router, app) = application_with_trust(
        agent,
        persistence,
        ApplicationScope {
            workspace_options: options,
            browser,
            pairing_code: code.clone(),
            local_owner_uid: local.context.effective_uid,
            owned_sessions_only: false,
            authority: Authority::Browser,
            local_settings: Some(local),
        },
        Some((trust, reset)),
    )?;
    Ok((router, app, code))
}

mod tailscale;

enum Source {
    Files {
        listen: SocketAddr,
        tls: TlsAcceptor,
    },
    Tailscale {
        listen: Option<SocketAddr>,
        default_port: u16,
    },
}

/// The TLS source is explicit. Neither path falls back to plaintext.
pub struct TrustedWeb {
    source: Source,
    origin: Option<String>,
    reset: bool,
}

fn tls_acceptor(certs: Vec<CertificateDer<'static>>, pem: &[u8]) -> Result<TlsAcceptor> {
    let key = PrivateKeyDer::from_pem_slice(pem)
        .map_err(|_| Error::Config("invalid PEM private key".into()))?;
    let server = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| Error::Config("cannot configure HTTPS".into()))?
    .with_no_client_auth()
    .with_single_cert(certs, key)
    .map_err(|_| Error::Config("invalid or mismatched TLS certificate and key".into()))?;
    Ok(TlsAcceptor::from(Arc::new(server)))
}

fn single_origin(origins: &[String]) -> Result<Option<String>> {
    match origins {
        [] => Ok(None),
        [origin] => Ok(Some(origin.clone())),
        _ => Err(Error::Config(
            "trusted web accepts only one HTTPS browser origin".into(),
        )),
    }
}

impl TrustedWeb {
    /// Opt in to local node discovery and certificate acquisition at serve time.
    pub fn tailscale(
        listen: Option<SocketAddr>,
        default_port: u16,
        origins: &[String],
        reset: bool,
    ) -> Result<Self> {
        Ok(Self {
            source: Source::Tailscale {
                listen,
                default_port,
            },
            origin: single_origin(origins)?,
            reset,
        })
    }

    pub fn new(
        listen: SocketAddr,
        origins: &[String],
        cert: &Path,
        key: &Path,
        reset: bool,
    ) -> Result<Self> {
        let origin = single_origin(origins)?;
        BrowserOrigins::trusted(listen, origin.as_deref())?;
        let certs = CertificateDer::pem_file_iter(cert)
            .map_err(|_| Error::Config("cannot open --web-tls-cert".into()))?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| Error::Config("invalid PEM certificate chain".into()))?;
        let key_file = aw_platform::open_private_existing(key, false)
            .map_err(|_| Error::Denied("--web-tls-key must be an owner-only private file"))?;
        let mut pem = zeroize::Zeroizing::new(Vec::with_capacity(65537));
        key_file.take(65537).read_to_end(&mut pem)?;
        if pem.len() > 65536 {
            return Err(Error::Limit("TLS private key is too large"));
        }
        Ok(Self {
            source: Source::Files {
                listen,
                tls: tls_acceptor(certs, &pem)?,
            },
            origin,
            reset,
        })
    }

    pub async fn serve<C>(
        self,
        agent: Agent,
        persistence: Option<PersistentSession>,
        options: Option<WorkspaceOptions>,
        local: LocalWebOptions,
        shutdown: C,
    ) -> Result<()>
    where
        C: Future<Output = ()> + Send + 'static,
    {
        WebLaunch::default()
            .serve_trusted(self, agent, persistence, options, local, shutdown)
            .await
    }
}

impl WebLaunch {
    pub async fn serve_trusted<C>(
        self,
        server: TrustedWeb,
        agent: Agent,
        persistence: Option<PersistentSession>,
        options: Option<WorkspaceOptions>,
        local: LocalWebOptions,
        shutdown: C,
    ) -> Result<()>
    where
        C: Future<Output = ()> + Send + 'static,
    {
        let (tcp, tls, origin) = match server.source {
            Source::Files { listen, tls } => (bind_web(listen).await?, tls, server.origin),
            Source::Tailscale {
                listen,
                default_port,
            } => {
                let (tcp, tls, origin) =
                    tailscale::bind(listen, default_port, server.origin).await?;
                (tcp, tls, Some(origin))
            }
        };
        let address = tcp.local_addr()?;
        let (router, app, code) = application(
            agent,
            persistence,
            options,
            local,
            address,
            origin.as_deref(),
            server.reset,
        )?;
        eprintln!(
            "aw web: https://{} (listening on {address})",
            app.0.browser.primary.authority
        );
        let remembered = lock(&app.0.auth).used;
        if remembered {
            eprintln!(
                "Trusted browsers remembered. Pair or revoke in Settings → Devices & Access. To revoke all, restart once with --web-reset-trust."
            );
        } else {
            eprintln!("Trust only your own private browser. Pairing grants owner access including Settings for 30 days.");
        }
        self.ready(&app, (!remembered).then_some(code.as_str()))?;
        serve_browser(
            Listener {
                tcp,
                tls,
                pending: FuturesUnordered::new(),
            },
            router,
            app,
            shutdown,
        )
        .await
    }
}
