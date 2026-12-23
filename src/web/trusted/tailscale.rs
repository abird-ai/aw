//! Opt-in owner startup only. Never infer a certificate name from a request,
//! a configured alias, a peer or the machine hostname.
use super::*;
use std::{net::IpAddr, process::Stdio};
use tokio::{io::AsyncReadExt, process::Command};
use zeroize::Zeroizing;

#[derive(Deserialize)]
struct Status {
    #[serde(rename = "BackendState")]
    state: String,
    #[serde(rename = "Self")]
    node: Option<Node>,
    #[serde(rename = "TailscaleIPs")]
    ips: Option<Vec<IpAddr>>,
    #[serde(rename = "CertDomains")]
    domains: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct Node {
    #[serde(rename = "DNSName")]
    dns: String,
}

impl Status {
    fn endpoint(&self, listen: Option<SocketAddr>, port: u16) -> Result<(SocketAddr, String)> {
        if self.state != "Running" {
            return Err(Error::Unavailable(
                "Tailscale must be running and signed in",
            ));
        }
        let host = self
            .node
            .as_ref()
            .and_then(|n| origin::machine_name(&n.dns))
            .filter(|name| {
                self.domains
                    .iter()
                    .flatten()
                    .any(|d| d.strip_suffix('.').unwrap_or(d).eq_ignore_ascii_case(name))
            })
            .ok_or(Error::Unavailable(
                "enable MagicDNS and HTTPS certificates for this Tailscale node",
            ))?;
        let address = match listen {
            Some(address) => address,
            None => {
                let ip = self
                    .ips
                    .iter()
                    .flatten()
                    .copied()
                    .map(|ip| ip.to_canonical())
                    .filter(|ip| !ip.is_unspecified() && !ip.is_loopback() && !ip.is_multicast())
                    .min_by_key(IpAddr::is_ipv6)
                    .ok_or(Error::Unavailable("no Tailscale address for this node"))?;
                SocketAddr::new(ip, port)
            }
        };
        Ok((address, host))
    }
}

// The certificate command returns BOTH PEM blocks on stdout. Do not spool
// them, inherit provider credentials or include child output in diagnostics.
async fn capture(
    program: &Path,
    args: &[&str],
    limit: usize,
    seconds: u64,
    failure: &'static str,
) -> Result<Zeroizing<Vec<u8>>> {
    let mut child = Command::new(program)
        .args(args)
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| Error::Unavailable("cannot start the local Tailscale CLI"))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or(Error::Unavailable(failure))?
        .take(limit as u64 + 1);
    let mut bytes = Zeroizing::new(Vec::with_capacity(limit + 1));
    let done = tokio::time::timeout(Duration::from_secs(seconds), async {
        stdout.read_to_end(&mut bytes).await?;
        std::io::Result::Ok(bytes.len() <= limit && child.wait().await?.success())
    })
    .await;
    if !matches!(done, Ok(Ok(true))) {
        let _ = child.kill().await;
        return Err(Error::Unavailable(failure));
    }
    Ok(bytes)
}

pub(super) async fn bind(
    listen: Option<SocketAddr>,
    default_port: u16,
    pinned: Option<String>,
) -> Result<(TcpListener, TlsAcceptor, String)> {
    let configured = std::env::var_os("AW_TAILSCALE").map(PathBuf::from);
    let cli = aw_platform::local_program(
        configured.as_deref(),
        &[
            "/usr/bin/tailscale",
            "/run/current-system/sw/bin/tailscale",
            "/usr/local/bin/tailscale",
        ],
    )
    .ok_or(Error::Unavailable(
        "install the Tailscale CLI or set AW_TAILSCALE to its absolute path",
    ))?;
    let status = capture(
        cli,
        &["status", "--json", "--peers=false"],
        1024 * 1024,
        5,
        "cannot read local Tailscale status; check tailscale status",
    )
    .await?;
    let node: Status = serde_json::from_slice(&status)
        .map_err(|_| Error::Unavailable("invalid Tailscale status response"))?;
    let (address, host) = node.endpoint(listen, default_port)?;
    let origin = pinned.unwrap_or_else(|| format!("https://{host}:0"));
    if origin::configured_url(address, &origin, true)?.host_str() != Some(host.as_str()) {
        return Err(Error::Config(
            "--web-browser-origin must use this node's Tailscale HTTPS name".into(),
        ));
    }

    // Avoid requesting a public certificate for an unusable listener.
    let tcp = bind_web(address).await?;
    eprintln!("aw web: requesting the node certificate via tailscale cert; issuance publishes the DNS name in public certificate logs.");
    let pem = capture(
        cli,
        &["cert", "--cert-file=-", "--key-file=-", &host],
        64 * 1024,
        90,
        "tailscale cert failed; check HTTPS enablement and this user's certificate permissions",
    )
    .await?;
    let certs = CertificateDer::pem_slice_iter(&pem)
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| Error::Config("invalid Tailscale certificate chain".into()))?;
    Ok((tcp, tls_acceptor(certs, &pem)?, origin))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_this_nodes_ip_and_certificate_not_a_peer_or_alias() {
        let mut status: Status = serde_json::from_str(
            r#"{
            "BackendState": "Running",
            "Self": {"DNSName":"dev.example.ts.net."},
            "CertDomains": ["other.example.ts.net","dev.example.ts.net"],
            "TailscaleIPs":["fd7a:115c:a1e0::2","100.100.10.2"]
        }"#,
        )
        .unwrap();
        let (address, host) = status.endpoint(None, 8787).unwrap();
        assert_eq!(address, "100.100.10.2:8787".parse().unwrap());
        assert_eq!(host, "dev.example.ts.net");
        let wildcard = "[::]:0".parse().unwrap();
        assert_eq!(status.endpoint(Some(wildcard), 8787).unwrap().0, wildcard);
        status.ips = Some(vec!["0.0.0.0".parse().unwrap()]);
        assert!(status.endpoint(None, 8787).is_err());
        status.domains = Some(vec!["other.example.ts.net".into()]);
        assert!(status.endpoint(Some(wildcard), 8787).is_err());
    }
}
