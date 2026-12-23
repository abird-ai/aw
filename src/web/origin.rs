//! Resolve trusted HTTP names once. Only a wildcard's numeric address and
//! interface-specific aliases depend on the accepted socket, never on DNS.
use super::*;
use axum::{extract::connect_info::Connected, serve::IncomingStream};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub(super) const UNKNOWN_HOST: &str = "unrecognized host";
pub(super) const HOST_HELP: &str = "aw: unrecognized host\n\n\
    Open a URL printed by aw. For another trusted name on a network listener,\n\
    set --web-browser-origin http://HOST:0 on the server.\n\
    Include --web-browser-origin auto to keep the default addresses.\n";

#[derive(Debug)]
pub(super) struct BrowserOrigin {
    pub(super) authority: String,
    pub(super) cookie_name: String,
}

impl BrowserOrigin {
    fn new(authority: String) -> Arc<Self> {
        Self::with_prefix(authority, "")
    }

    fn with_prefix(authority: String, prefix: &str) -> Arc<Self> {
        let digest = Sha256::digest(authority.as_bytes());
        let suffix = u64::from_be_bytes(digest[..8].try_into().unwrap());
        Arc::new(Self {
            authority,
            cookie_name: format!("{prefix}aw_session_{suffix:016x}"),
        })
    }

    // HTTP cookies are host-only but not port-scoped. Bind the session to
    // the full validated authority as well as naming its cookie separately.
    pub(super) fn cookie_hash(&self, token: &str) -> [u8; 32] {
        Sha256::new()
            .chain_update(self.authority.as_bytes())
            .chain_update([0])
            .chain_update(token.as_bytes())
            .finalize()
            .into()
    }
}

#[derive(Clone, Default)]
pub(super) struct WebDestination(Option<(IpAddr, Arc<BrowserOrigin>)>);

impl WebDestination {
    pub(super) fn new(address: SocketAddr) -> Self {
        Self(Some((
            address.ip().to_canonical(),
            BrowserOrigin::new(http_authority(address)),
        )))
    }
}

impl Connected<IncomingStream<'_, TcpListener>> for WebDestination {
    fn connect_info(stream: IncomingStream<'_, TcpListener>) -> Self {
        stream.io().local_addr().map(Self::new).unwrap_or_default()
    }
}

pub(super) fn http_authority(address: SocketAddr) -> String {
    let ip = address.ip().to_canonical();
    if address.port() != 80 {
        return SocketAddr::new(ip, address.port()).to_string();
    }
    match ip {
        IpAddr::V4(_) => ip.to_string(),
        IpAddr::V6(_) => format!("[{ip}]"),
    }
}

fn configured_authority(address: SocketAddr, value: &str, https: bool) -> Result<String> {
    let url = configured_url(address, value, https)?;
    Ok(url[url::Position::BeforeHost..url::Position::AfterPort].to_owned())
}

pub(super) fn configured_url(address: SocketAddr, value: &str, https: bool) -> Result<url::Url> {
    let (scheme, usage) = if https {
        ("https://", "trusted mode requires one --web-browser-origin https://HOST[:PORT] without credentials, path, query or fragment")
    } else {
        ("http://", "--web-browser-origin expects auto or http://HOST[:PORT] without credentials, path, query or fragment")
    };
    let invalid = || Error::Config(usage.into());
    let raw = value.strip_prefix(scheme).ok_or_else(invalid)?;
    let raw = raw.strip_suffix('/').unwrap_or(raw);
    if raw.is_empty()
        || raw.contains(['@', '/', '\\', '?', '#', '%', '*'])
        || raw.ends_with(':')
        || raw.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(invalid());
    }
    let mut url = url::Url::parse(value).map_err(|_| invalid())?;
    let local = match url.host().ok_or_else(invalid)? {
        url::Host::Domain(name) => name == "localhost",
        url::Host::Ipv4(ip) if !ip.is_unspecified() => ip.is_loopback(),
        url::Host::Ipv6(ip) if !ip.is_unspecified() => ip.is_loopback(),
        _ => return Err(invalid()),
    };
    // A pinned HTTPS name may reach a trusted listener through a local forward.
    if !https && address.ip().is_loopback() && !local {
        return Err(Error::Config(
            "local browser origin requires localhost or a loopback IP".into(),
        ));
    }
    if url.port() == Some(0) {
        url.set_port(Some(address.port())).map_err(|_| invalid())?;
    }
    Ok(url)
}

fn named_authority(name: &str, port: u16) -> String {
    if port == 80 {
        name.to_owned()
    } else {
        format!("{name}:{port}")
    }
}

// Do not turn numeric host spellings, placeholders or authority syntax
// from the OS into additional IPs, ports or loopback names.
pub(super) fn machine_name(name: &str) -> Option<String> {
    let name = name.strip_suffix('.').unwrap_or(name);
    if name.len() > 253
        || !name.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return None;
    }
    match url::Host::parse(name).ok()? {
        url::Host::Domain(name) if name != "localhost" && !name.ends_with(".localhost") => {
            Some(name)
        }
        _ => None,
    }
}

struct Wildcard {
    localhost: Arc<BrowserOrigin>,
    interfaces: BTreeMap<IpAddr, Vec<Arc<BrowserOrigin>>>,
}

pub(super) struct BrowserOrigins {
    // On a wildcard this is an announcement link, not a global allowlist entry.
    pub(super) primary: Arc<BrowserOrigin>,
    aliases: Vec<Arc<BrowserOrigin>>,
    wildcard: Option<Wildcard>,
}

impl BrowserOrigins {
    pub(super) fn pinned(authority: String) -> Self {
        Self::single(BrowserOrigin::new(authority))
    }

    fn single(primary: Arc<BrowserOrigin>) -> Self {
        Self {
            primary,
            aliases: Vec::new(),
            wildcard: None,
        }
    }

    pub(super) fn trusted(address: SocketAddr, origin: Option<&str>) -> Result<Self> {
        let authority = match origin {
            Some(value) => configured_authority(address, value, true)?,
            None if address.ip().is_unspecified() => {
                return Err(Error::Config(
                    "trusted wildcard listener requires --web-browser-origin https://HOST:0".into(),
                ))
            }
            None => configured_authority(address, &format!("https://{address}"), true)?,
        };
        Ok(Self::single(BrowserOrigin::with_prefix(
            authority, "__Host-",
        )))
    }

    fn add(&mut self, authority: String) {
        if (self.wildcard.is_some() || self.primary.authority != authority)
            && !self.aliases.iter().any(|site| site.authority == authority)
        {
            self.aliases.push(BrowserOrigin::new(authority));
        }
    }

    pub(super) fn automatic(address: SocketAddr, hostname: Option<&str>, hosts: &str) -> Self {
        let port = address.port();
        let wildcard = address.ip().is_unspecified();
        let local = if address.is_ipv4() {
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        } else {
            IpAddr::V6(Ipv6Addr::LOCALHOST)
        };
        let mut origins = Self::pinned(http_authority(if wildcard {
            SocketAddr::new(local, port)
        } else {
            address
        }));
        let localhost = named_authority("localhost", port);
        if address.ip().is_loopback() {
            origins.add(localhost);
            return origins;
        }
        if wildcard {
            origins.wildcard = Some(Wildcard {
                localhost: BrowserOrigin::new(localhost),
                interfaces: BTreeMap::new(),
            });
        }
        if let Some(name) = hostname.and_then(machine_name) {
            origins.add(named_authority(&name, port));
        }
        for line in hosts.lines() {
            let mut fields = line
                .split('#')
                .next()
                .unwrap_or_default()
                .split_ascii_whitespace();
            let Some(ip) = fields.next().and_then(|raw| raw.parse::<IpAddr>().ok()) else {
                continue;
            };
            let ip = ip.to_canonical();
            if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
                continue;
            }
            for name in fields.filter_map(machine_name) {
                let authority = named_authority(&name, port);
                if let Some(wildcard) = &mut origins.wildcard {
                    wildcard
                        .interfaces
                        .entry(ip)
                        .or_default()
                        .push(BrowserOrigin::new(authority));
                } else if ip == address.ip().to_canonical() {
                    origins.add(authority);
                }
            }
        }
        origins
    }

    pub(super) fn select<'a>(&'a self, request: &'a Request) -> ApiResult<&'a Arc<BrowserOrigin>> {
        let mut hosts = request.headers().get_all(header::HOST).iter();
        let host = hosts
            .next()
            .and_then(|v| v.to_str().ok())
            .filter(|_| hosts.next().is_none())
            .ok_or(ApiError(StatusCode::FORBIDDEN, UNKNOWN_HOST))?;
        let matches = |site: &Arc<BrowserOrigin>| site.authority.eq_ignore_ascii_case(host);
        if let Some(wildcard) = &self.wildcard {
            let (ip, site) = request
                .extensions()
                .get::<ConnectInfo<WebDestination>>()
                .and_then(|ConnectInfo(dest)| dest.0.as_ref())
                .ok_or(ApiError(
                    StatusCode::FORBIDDEN,
                    "unknown listener destination",
                ))?;
            if matches(site) {
                return Ok(site);
            }
            if ip.is_loopback() && matches(&wildcard.localhost) {
                return Ok(&wildcard.localhost);
            }
            if let Some(alias) = wildcard
                .interfaces
                .get(ip)
                .and_then(|names| names.iter().find(|s| matches(s)))
            {
                return Ok(alias);
            }
        } else if matches(&self.primary) {
            return Ok(&self.primary);
        }
        self.aliases
            .iter()
            .find(|site| matches(site))
            .ok_or(ApiError(StatusCode::FORBIDDEN, UNKNOWN_HOST))
    }
}

// Ignore unavailable, untrusted or unusually large system configuration.
// No resolver calls, environment-derived paths or vendor-specific services.
#[cfg(unix)]
fn system_hosts() -> Option<String> {
    use std::{io::Read, os::unix::fs::MetadataExt};
    const LIMIT: u64 = 256 * 1024;
    let file = std::fs::File::open("/etc/hosts").ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.uid() != 0 || meta.mode() & 0o022 != 0 || meta.len() > LIMIT {
        return None;
    }
    let mut hosts = String::new();
    file.take(LIMIT + 1).read_to_string(&mut hosts).ok()?;
    (hosts.len() as u64 <= LIMIT).then_some(hosts)
}

/// Validate explicit pins without reading host aliases or acquiring certificates.
pub fn validate_launch_origins(address: SocketAddr, values: &[String], https: bool) -> Result<()> {
    for value in values {
        if https || value != "auto" {
            configured_url(address, value, https)?;
        }
    }
    Ok(())
}

pub(super) fn resolve_browser_origin(
    address: SocketAddr,
    configured: impl IntoIterator<Item = String>,
) -> Result<BrowserOrigins> {
    let mut auto = false;
    let mut pins = Vec::new();
    for raw in configured {
        if raw == "auto" {
            auto = true;
        } else {
            pins.push(configured_authority(address, &raw, false)?);
        }
    }
    let automatic = auto || pins.is_empty();
    let mut pins = pins.into_iter();
    let mut origins = if automatic {
        let network = !address.ip().is_loopback();
        let hostname = network.then(aw_platform::local_hostname).flatten();
        #[cfg(unix)]
        let hosts = network.then(system_hosts).flatten();
        #[cfg(not(unix))]
        let hosts: Option<String> = None;
        BrowserOrigins::automatic(
            address,
            hostname.as_deref().and_then(|name| name.to_str()),
            hosts.as_deref().unwrap_or_default(),
        )
    } else {
        BrowserOrigins::pinned(pins.next().unwrap())
    };
    for pin in pins {
        origins.add(pin);
    }
    Ok(origins)
}

pub(super) fn announce_web(address: SocketAddr, browser: &BrowserOrigins) {
    let primary = &browser.primary.authority;
    if *primary == http_authority(address) {
        eprintln!("aw web: http://{primary}");
    } else {
        eprintln!("aw web: http://{primary} (listening on {address})");
    }
    for alias in &browser.aliases {
        eprintln!("  Also: http://{}", alias.authority);
    }
    if let Some(wildcard) = &browser.wildcard {
        eprintln!("  Local: http://{}", wildcard.localhost.authority);
        eprintln!(
            "From another device, use a listed hostname or this machine's IP on port {}.",
            address.port()
        );
    }
    if !address.ip().is_loopback() {
        eprintln!("Network listener · HTTP is not encrypted. Use only on a trusted network or through a secure tunnel.");
    }
}
