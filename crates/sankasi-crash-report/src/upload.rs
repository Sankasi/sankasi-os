//! BL3297: the upload. HTTPS only, TLS 1.3 only (a server that does not speak it is refused), one POST of the JSON payload. The network and the
//! transport are traits so the queue and the consent rule are tested without a server; the real transport is tested against a local TLS 1.3 server.

use std::sync::Arc;

#[derive(Debug, PartialEq, Eq)]
pub enum UploadError {
    /// no way to the server, a TLS failure, a timeout, or a 5xx: worth trying again later
    Transient(String),
    /// the server refused the report (4xx other than 408 and 429): trying again will not help
    Rejected(u16),
    /// the address is not an https address
    NotHttps,
}

pub trait Transport {
    fn post(&self, url: &str, body: &[u8]) -> Result<(), UploadError>;
}

pub trait Network {
    fn online(&self) -> bool;
}

/// NetworkManager's connectivity check; without NetworkManager the answer is "online" and the upload itself decides.
pub struct NetworkManagerNetwork;

impl Network for NetworkManagerNetwork {
    fn online(&self) -> bool {
        let out = std::process::Command::new("busctl")
            .args(["--system", "call", "org.freedesktop.NetworkManager", "/org/freedesktop/NetworkManager", "org.freedesktop.NetworkManager", "CheckConnectivity"])
            .stdin(std::process::Stdio::null())
            .output();
        match out {
            Ok(o) if o.status.success() => {
                let s = String::from_utf8_lossy(&o.stdout);
                let mut it = s.split_whitespace();
                !matches!((it.next(), it.next()), (Some("u"), Some("1" | "2" | "3")))
            }
            _ => true,
        }
    }
}

/// HTTPS over rustls with TLS 1.3 as the only version.
pub struct TlsTransport {
    agent: ureq::Agent,
}

impl TlsTransport {
    /// With the web's root certificates and, in tests, extra ones.
    pub fn new(extra_roots: Vec<rustls::pki_types::CertificateDer<'static>>) -> TlsTransport {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        for c in extra_roots {
            let _ = roots.add(c);
        }
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("TLS 1.3 is supported")
            .with_root_certificates(roots)
            .with_no_client_auth();
        let agent = ureq::AgentBuilder::new().tls_config(Arc::new(config)).timeout(std::time::Duration::from_secs(30)).build();
        TlsTransport { agent }
    }
}

impl Transport for TlsTransport {
    fn post(&self, url: &str, body: &[u8]) -> Result<(), UploadError> {
        if !url.starts_with("https://") {
            return Err(UploadError::NotHttps);
        }
        match self.agent.post(url).set("Content-Type", "application/json").send_bytes(body) {
            Ok(_) => Ok(()),
            Err(ureq::Error::Status(code, _)) if (400..500).contains(&code) && code != 408 && code != 429 => Err(UploadError::Rejected(code)),
            Err(ureq::Error::Status(code, _)) => Err(UploadError::Transient(format!("the server answered {code}"))),
            Err(e) => Err(UploadError::Transient(e.to_string())),
        }
    }
}

/// Where reports go: `SANKASI_CRASH_URL`, else the first line of `/etc/sankasi/crash-upload-url`. None: no server is set up and reports wait.
pub fn endpoint() -> Option<String> {
    std::env::var("SANKASI_CRASH_URL").ok().filter(|u| !u.is_empty()).or_else(|| std::fs::read_to_string("/etc/sankasi/crash-upload-url").ok().and_then(|t| t.lines().next().map(|l| l.trim().to_string())).filter(|u| !u.is_empty()))
}
