//! BL2517: VPN and Proxy configuration for the Network settings pane.
//!
//! Supports importing OpenVPN (.ovpn) and WireGuard (.conf) connection files,
//! tracking tunnel status (bytes transferred, connection duration), and
//! system-wide HTTP/SOCKS proxy configuration with PAC URL validation.
//!
//! Status indicators use accent dot for connected, danger for error per
//! look-and-feel.md §1.1.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::{Duration, Instant};

// ── VPN Connection Types ────────────────────────────────────────────────

/// Supported VPN protocol types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VpnProtocol {
    OpenVpn,
    WireGuard,
    /// BL3098: NetworkManager keyfile format (.nmconnection).
    NmConnection,
    /// BL3098: Cisco PCF (IPSec) format.
    Pcf,
}

/// BL3098: preview information shown before importing a VPN config.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VpnImportPreview {
    /// Server / gateway address extracted from the config.
    pub server: String,
    /// Detected protocol.
    pub protocol: VpnProtocol,
    /// Authentication type (e.g., "Certificate", "Password", "PSK").
    pub auth_type: String,
    /// Human-readable connection name.
    pub name: String,
}

impl VpnProtocol {
    /// Detect protocol from file extension or content.
    pub fn detect(filename: &str, content: &str) -> Option<Self> {
        if filename.ends_with(".ovpn") {
            return Some(Self::OpenVpn);
        }
        if filename.ends_with(".conf") && content.contains("[Interface]") {
            return Some(Self::WireGuard);
        }
        // BL3098: .nmconnection is NetworkManager keyfile format.
        if filename.ends_with(".nmconnection") {
            return Some(Self::NmConnection);
        }
        // BL3098: .pcf is Cisco IPSec format.
        if filename.ends_with(".pcf") {
            return Some(Self::Pcf);
        }
        // Content-based detection for ambiguous extensions.
        if content.contains("client") && content.contains("remote ") && content.contains("dev tun") {
            return Some(Self::OpenVpn);
        }
        if content.contains("[Interface]") && content.contains("PrivateKey") {
            return Some(Self::WireGuard);
        }
        // BL3098: content-based NmConnection detection (keyfile with [connection] and type=vpn).
        if content.contains("[connection]") && content.contains("type=vpn") {
            return Some(Self::NmConnection);
        }
        // BL3098: content-based PCF detection ([main] section with Host=).
        if content.contains("[main]") && content.contains("Host=") {
            return Some(Self::Pcf);
        }
        None
    }
}

/// BL3098: generate a preview of a VPN config before importing.
/// Returns server, protocol, auth type and name extracted from the config.
pub fn preview_vpn_config(filename: &str, content: &str) -> Result<VpnImportPreview, String> {
    let protocol = VpnProtocol::detect(filename, content)
        .ok_or_else(|| format!("Unsupported VPN config format: '{}'", filename))?;
    match protocol {
        VpnProtocol::OpenVpn => preview_openvpn(filename, content),
        VpnProtocol::WireGuard => preview_wireguard(filename, content),
        VpnProtocol::NmConnection => preview_nmconnection(filename, content),
        VpnProtocol::Pcf => preview_pcf(filename, content),
    }
}

fn preview_openvpn(filename: &str, content: &str) -> Result<VpnImportPreview, String> {
    let conn = parse_openvpn_config(filename, content)?;
    let server = content
        .lines()
        .find(|l| l.trim().starts_with("remote "))
        .map(|l| {
            let parts: Vec<&str> = l.trim().split_whitespace().collect();
            parts.get(1).unwrap_or(&"unknown").to_string()
        })
        .unwrap_or_else(|| "unknown".into());
    let auth_type = if content.contains("auth-user-pass") {
        "Password"
    } else if content.contains("cert ") || content.contains("<cert>") {
        "Certificate"
    } else {
        "Certificate"
    };
    Ok(VpnImportPreview {
        server,
        protocol: VpnProtocol::OpenVpn,
        auth_type: auth_type.into(),
        name: conn.name,
    })
}

fn preview_wireguard(filename: &str, content: &str) -> Result<VpnImportPreview, String> {
    let conn = parse_wireguard_config(filename, content)?;
    let server = content
        .lines()
        .find(|l| l.trim().starts_with("Endpoint"))
        .map(|l| l.split('=').nth(1).unwrap_or("unknown").trim().to_string())
        .unwrap_or_else(|| "unknown".into());
    Ok(VpnImportPreview {
        server,
        protocol: VpnProtocol::WireGuard,
        auth_type: "PublicKey".into(),
        name: conn.name,
    })
}

/// BL3098: parse a NetworkManager .nmconnection keyfile into a VpnConnection.
pub fn parse_nmconnection_config(filename: &str, content: &str) -> Result<VpnConnection, String> {
    if !content.contains("[connection]") {
        return Err("Missing [connection] section".into());
    }
    if !content.contains("type=vpn") {
        return Err("Not a VPN connection (missing type=vpn)".into());
    }
    let name = content
        .lines()
        .find(|l| l.trim().starts_with("id="))
        .map(|l| l.splitn(2, '=').nth(1).unwrap_or("").trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            filename
                .strip_suffix(".nmconnection")
                .unwrap_or(filename)
                .to_string()
        });
    Ok(VpnConnection {
        name,
        protocol: VpnProtocol::NmConnection,
        state: TunnelState::Disconnected,
        bytes_rx: 0,
        bytes_tx: 0,
        connected_at: None,
        config_content: content.to_string(),
    })
}

fn preview_nmconnection(filename: &str, content: &str) -> Result<VpnImportPreview, String> {
    let conn = parse_nmconnection_config(filename, content)?;
    // Extract gateway from [vpn] section.
    let server = content
        .lines()
        .find(|l| l.trim().starts_with("gateway=") || l.trim().starts_with("server="))
        .map(|l| l.splitn(2, '=').nth(1).unwrap_or("unknown").trim().to_string())
        .unwrap_or_else(|| "unknown".into());
    // BL3098: check certificate presence before password flags — cert takes precedence
    // when both are present (certificate-based auth with optional password fallback).
    let auth_type = if content.contains("cert=") || content.contains("certificate=") {
        "Certificate"
    } else if content.contains("password-flags=") || content.contains("secret=") {
        "Password"
    } else {
        "Unknown"
    };
    Ok(VpnImportPreview {
        server,
        protocol: VpnProtocol::NmConnection,
        auth_type: auth_type.into(),
        name: conn.name,
    })
}

/// BL3098: parse a Cisco PCF (IPSec) file into a VpnConnection.
pub fn parse_pcf_config(filename: &str, content: &str) -> Result<VpnConnection, String> {
    if !content.contains("[main]") {
        return Err("Missing [main] section in PCF file".into());
    }
    if !content.contains("Host=") {
        return Err("Missing Host= in PCF file".into());
    }
    let name = content
        .lines()
        .find(|l| l.trim().starts_with("Description="))
        .map(|l| l.splitn(2, '=').nth(1).unwrap_or("").trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            filename
                .strip_suffix(".pcf")
                .unwrap_or(filename)
                .to_string()
        });
    Ok(VpnConnection {
        name,
        protocol: VpnProtocol::Pcf,
        state: TunnelState::Disconnected,
        bytes_rx: 0,
        bytes_tx: 0,
        connected_at: None,
        config_content: content.to_string(),
    })
}

fn preview_pcf(filename: &str, content: &str) -> Result<VpnImportPreview, String> {
    let conn = parse_pcf_config(filename, content)?;
    let server = content
        .lines()
        .find(|l| l.trim().starts_with("Host="))
        .map(|l| l.splitn(2, '=').nth(1).unwrap_or("unknown").trim().to_string())
        .unwrap_or_else(|| "unknown".into());
    let auth_type = if content.contains("GroupPwd=") || content.contains("enc_GroupPwd=") {
        "PSK"
    } else if content.contains("Username=") {
        "Password"
    } else {
        "PSK"
    };
    Ok(VpnImportPreview {
        server,
        protocol: VpnProtocol::Pcf,
        auth_type: auth_type.into(),
        name: conn.name,
    })
}

/// Current state of a VPN tunnel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TunnelState {
    /// Not connected.
    Disconnected,
    /// Connecting in progress.
 #[allow(dead_code)]
    Connecting,
    /// Connected and transferring data.
    Connected,
    /// Error occurred; carries a human-readable message.
    Error(String),
}

/// A VPN connection profile imported from a config file.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct VpnConnection {
    /// Human-readable name (derived from filename or config).
    pub name: String,
    /// Protocol type.
    pub protocol: VpnProtocol,
    /// Current tunnel state.
    pub state: TunnelState,
    /// Bytes received since connection started.
    pub bytes_rx: u64,
    /// Bytes sent since connection started.
    pub bytes_tx: u64,
    /// When the current connection was established (None if disconnected).
    pub connected_at: Option<Instant>,
    /// The raw config content (for re-export or editing).
    pub config_content: String,
}

impl VpnConnection {
    /// Connection duration since `connected_at`, or zero if not connected.
    pub fn duration(&self) -> Duration {
        self.connected_at
            .map(|t| t.elapsed())
            .unwrap_or(Duration::ZERO)
    }

    /// Format duration as "Xh Ym Zs" or "Zs" for short durations.
    pub fn duration_display(&self) -> String {
        let secs = self.duration().as_secs();
        if secs < 60 {
            format!("{}s", secs)
        } else if secs < 3600 {
            format!("{}m {}s", secs / 60, secs % 60)
        } else {
            format!("{}h {}m {}s", secs / 3600, (secs % 3600) / 60, secs % 60)
        }
    }

    /// Format byte count as human-readable string.
    pub fn bytes_display(rx: u64, tx: u64) -> String {
        let fmt = |b: u64| -> String {
            if b < 1024 {
                format!("{} B", b)
            } else if b < 1024 * 1024 {
                format!("{:.1} KiB", b as f64 / 1024.0)
            } else if b < 1024 * 1024 * 1024 {
                format!("{:.1} MiB", b as f64 / (1024.0 * 1024.0))
            } else {
                format!("{:.2} GiB", b as f64 / (1024.0 * 1024.0 * 1024.0))
            }
        };
        format!("↓{} ↑{}", fmt(rx), fmt(tx))
    }
}

/// Parse a WireGuard .conf file into a VpnConnection.
/// Extracts the interface name from `[Interface]` section or uses filename.
pub fn parse_wireguard_config(filename: &str, content: &str) -> Result<VpnConnection, String> {
    if !content.contains("[Interface]") {
        return Err("Missing [Interface] section".into());
    }
    if !content.contains("PrivateKey") {
        return Err("Missing PrivateKey in [Interface]".into());
    }
    // Extract name from Address line or fall back to filename stem.
    let name = content
        .lines()
        .find(|l| l.trim().starts_with("# Name =") || l.trim().starts_with("#Name="))
        .map(|l| l.split('=').nth(1).unwrap_or("").trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            filename
                .strip_suffix(".conf")
                .unwrap_or(filename)
                .to_string()
        });

    Ok(VpnConnection {
        name,
        protocol: VpnProtocol::WireGuard,
        state: TunnelState::Disconnected,
        bytes_rx: 0,
        bytes_tx: 0,
        connected_at: None,
        config_content: content.to_string(),
    })
}

/// Parse an OpenVPN .ovpn file into a VpnConnection.
pub fn parse_openvpn_config(filename: &str, content: &str) -> Result<VpnConnection, String> {
    // Minimal validation: must have remote directive and dev tun/tap.
    if !content.contains("remote ") {
        return Err("Missing 'remote' directive".into());
    }
    if !content.contains("dev tun") && !content.contains("dev tap") {
        return Err("Missing 'dev tun' or 'dev tap' directive".into());
    }
    let name = content
        .lines()
        .find(|l| l.trim().starts_with("# Name =") || l.trim().starts_with("#Name="))
        .map(|l| l.split('=').nth(1).unwrap_or("").trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            filename
                .strip_suffix(".ovpn")
                .unwrap_or(filename)
                .to_string()
        });

    Ok(VpnConnection {
        name,
        protocol: VpnProtocol::OpenVpn,
        state: TunnelState::Disconnected,
        bytes_rx: 0,
        bytes_tx: 0,
        connected_at: None,
        config_content: content.to_string(),
    })
}

/// Import a VPN config file by auto-detecting protocol.
/// BL3098: supports .ovpn, .nmconnection, .pcf in addition to WireGuard .conf.
pub fn import_vpn_config(filename: &str, content: &str) -> Result<VpnConnection, String> {
    match VpnProtocol::detect(filename, content) {
        Some(VpnProtocol::WireGuard) => parse_wireguard_config(filename, content),
        Some(VpnProtocol::OpenVpn) => parse_openvpn_config(filename, content),
        Some(VpnProtocol::NmConnection) => parse_nmconnection_config(filename, content),
        Some(VpnProtocol::Pcf) => parse_pcf_config(filename, content),
        None => Err(format!(
            "Unsupported VPN config format: '{}' - expected .ovpn, .nmconnection, .pcf, or WireGuard .conf",
            filename
        )),
    }
}

// ── Proxy Configuration ─────────────────────────────────────────────────

/// System-wide proxy mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProxyMode {
    /// No proxy.
    None,
    /// Manual HTTP/SOCKS proxy.
    Manual,
    /// Auto-config via PAC URL.
    Pac,
}

/// Proxy configuration for the system.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct ProxyConfig {
    pub mode: ProxyMode,
    /// HTTP proxy host:port (e.g., "proxy.example.com:8080").
    pub http_proxy: String,
    /// SOCKS proxy host:port.
    pub socks_proxy: String,
    /// PAC URL for auto-config.
    pub pac_url: String,
    /// Comma-separated list of hosts to bypass proxy.
    pub ignore_hosts: String,
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            mode: ProxyMode::None,
            http_proxy: String::new(),
            socks_proxy: String::new(),
            pac_url: String::new(),
            ignore_hosts: "localhost,127.0.0.1".into(),
        }
    }
}

impl ProxyConfig {
    /// Validate the PAC URL format. Returns Ok(()) if valid or mode is not Pac.
    pub fn validate_pac_url(&self) -> Result<(), String> {
        if self.mode != ProxyMode::Pac {
            return Ok(());
        }
        if self.pac_url.is_empty() {
            return Err("PAC URL is required when using auto-config mode".into());
        }
        if !self.pac_url.starts_with("http://") && !self.pac_url.starts_with("https://") {
            return Err("PAC URL must start with http:// or https://".into());
        }
        // Basic URL structure check.
        if !self.pac_url.contains('.') {
            return Err("PAC URL appears malformed (no domain)".into());
        }
        Ok(())
    }

    /// Validate manual proxy host:port format.
    pub fn validate_manual(&self) -> Result<(), String> {
        if self.mode != ProxyMode::Manual {
            return Ok(());
        }
        if self.http_proxy.is_empty() && self.socks_proxy.is_empty() {
            return Err("At least one proxy (HTTP or SOCKS) must be configured".into());
        }
        for (label, addr) in [("HTTP", &self.http_proxy), ("SOCKS", &self.socks_proxy)] {
            if addr.is_empty() {
                continue;
            }
            if !addr.contains(':') {
                return Err(format!("{} proxy must be in host:port format", label));
            }
            let port_str = addr.rsplit(':').next().unwrap_or("");
            if port_str.parse::<u16>().is_err() {
                return Err(format!("{} proxy port '{}' is not a valid number", label, port_str));
            }
        }
        Ok(())
    }
}

// ── Fake State for Headless Testing ─────────────────────────────────────

thread_local! {
    static FAKE_VPN_CONNECTIONS: std::cell::RefCell<Vec<VpnConnection>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static FAKE_PROXY_CONFIG: std::cell::RefCell<Option<ProxyConfig>> =
        const { std::cell::RefCell::new(None) };
}

/// Install fake VPN connections for testing.
pub fn install_fake_vpn_connections(conns: Vec<VpnConnection>) {
    FAKE_VPN_CONNECTIONS.with(|c| *c.borrow_mut() = conns);
}

/// Clear fake VPN connections.
pub fn remove_fake_vpn_connections() {
    FAKE_VPN_CONNECTIONS.with(|c| c.borrow_mut().clear());
}

/// Get VPN connections (fake if installed, empty otherwise).
pub fn get_vpn_connections() -> Vec<VpnConnection> {
    FAKE_VPN_CONNECTIONS.with(|c| c.borrow().clone())
}

/// Install fake proxy config for testing.
pub fn install_fake_proxy_config(cfg: ProxyConfig) {
    FAKE_PROXY_CONFIG.with(|c| *c.borrow_mut() = Some(cfg));
}

/// Clear fake proxy config.
pub fn remove_fake_proxy_config() {
    FAKE_PROXY_CONFIG.with(|c| *c.borrow_mut() = None);
}

/// Get proxy config (fake if installed, default otherwise).
pub fn get_proxy_config() -> ProxyConfig {
    FAKE_PROXY_CONFIG
        .with(|c| c.borrow().clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod bl2517_tests {
    use super::*;

    const SAMPLE_WIREGUARD_CONF: &str = "\
# Name = My VPN Server
[Interface]
PrivateKey = AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=
Address = 10.0.0.2/24
DNS = 1.1.1.1

[Peer]
PublicKey = AbCdEfGhIjKlMnOpQrStUvWxYz1234567890ABCDEF0=
Endpoint = vpn.example.com:51820
AllowedIPs = 0.0.0.0/0
PersistentKeepalive = 25
";

    const SAMPLE_OPENVPN_CONF: &str = "\
# Name = Office VPN
client
dev tun
proto udp
remote vpn.office.example.com 1194
resolv-retry infinite
nobind
persist-key
persist-tun
ca ca.crt
cert client.crt
key client.key
cipher AES-256-GCM
verb 3
";

    #[test]
    fn bl2517_import_wireguard_config_parses_name_and_protocol() {
        let conn = import_vpn_config("my-vpn.conf", SAMPLE_WIREGUARD_CONF)
            .expect("must parse valid WireGuard config");
        assert_eq!(conn.name, "My VPN Server", "BL2517: name from comment header");
        assert_eq!(conn.protocol, VpnProtocol::WireGuard);
        assert_eq!(conn.state, TunnelState::Disconnected);
        assert_eq!(conn.bytes_rx, 0);
        assert_eq!(conn.bytes_tx, 0);
        assert!(conn.connected_at.is_none());
    }

    #[test]
    fn bl2517_import_openvpn_config_parses_name_and_protocol() {
        let conn = import_vpn_config("office.ovpn", SAMPLE_OPENVPN_CONF)
            .expect("must parse valid OpenVPN config");
        assert_eq!(conn.name, "Office VPN", "BL2517: name from comment header");
        assert_eq!(conn.protocol, VpnProtocol::OpenVpn);
        assert_eq!(conn.state, TunnelState::Disconnected);
    }

    #[test]
    fn bl2517_import_rejects_invalid_config() {
        let result = import_vpn_config("random.txt", "not a vpn config");
        assert!(result.is_err(), "BL2517: must reject unrecognised config");
        let err = result.unwrap_err();
        assert!(
            err.contains("Unsupported VPN config format"), // BL3098 reworded the refusal
            "BL2517: error must mention protocol detection: {}",
            err
        );
    }

    #[test]
    fn bl2517_wireguard_missing_interface_section_rejected() {
        let result = parse_wireguard_config("bad.conf", "[Peer]\nPublicKey = abc");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("[Interface]"));
    }

    #[test]
    fn bl2517_tunnel_state_transitions_and_byte_counters() {
        let mut conn = import_vpn_config("test.conf", SAMPLE_WIREGUARD_CONF).unwrap();
        assert_eq!(conn.state, TunnelState::Disconnected);
        assert_eq!(conn.duration(), Duration::ZERO);

        // Simulate connection.
        conn.state = TunnelState::Connected;
        conn.connected_at = Some(Instant::now() - Duration::from_secs(125));
        conn.bytes_rx = 1024 * 1024 * 5; // 5 MiB
        conn.bytes_tx = 1024 * 512; // 512 KiB

        assert_eq!(conn.state, TunnelState::Connected);
        let dur = conn.duration();
        assert!(dur >= Duration::from_secs(125), "BL2517: duration must reflect elapsed time");
        assert!(
            conn.duration_display().contains("m"),
            "BL2517: 125s must display as minutes: {}",
            conn.duration_display()
        );

        let bytes = VpnConnection::bytes_display(conn.bytes_rx, conn.bytes_tx);
        assert!(
            bytes.contains("MiB"),
            "BL2517: 5 MiB rx must show MiB: {}",
            bytes
        );
        assert!(
            bytes.contains("KiB"),
            "BL2517: 512 KiB tx must show KiB: {}",
            bytes
        );
    }

    #[test]
    fn bl2517_error_state_carries_message() {
        let mut conn = import_vpn_config("test.conf", SAMPLE_WIREGUARD_CONF).unwrap();
        conn.state = TunnelState::Error("handshake timeout".into());
        match &conn.state {
            TunnelState::Error(msg) => assert_eq!(msg, "handshake timeout"),
            other => panic!("BL2517: expected Error state, got {:?}", other),
        }
    }

    #[test]
    fn bl2517_proxy_pac_url_validation() {
        let mut cfg = ProxyConfig {
            mode: ProxyMode::Pac,
            pac_url: "https://proxy.example.com/auto.pac".into(),
            ..Default::default()
        };
        assert!(cfg.validate_pac_url().is_ok(), "BL2517: valid PAC URL must pass");

        cfg.pac_url = String::new();
        assert!(cfg.validate_pac_url().is_err(), "BL2517: empty PAC URL must fail");

        cfg.pac_url = "ftp://invalid.example.com/pac".into();
        assert!(cfg.validate_pac_url().is_err(), "BL2517: non-http PAC URL must fail");

        cfg.pac_url = "notaurl".into();
        assert!(cfg.validate_pac_url().is_err(), "BL2517: malformed PAC URL must fail");

        // Non-PAC mode skips validation.
        cfg.mode = ProxyMode::None;
        cfg.pac_url = String::new();
        assert!(cfg.validate_pac_url().is_ok(), "BL2517: None mode skips PAC validation");
    }

    #[test]
    fn bl2517_proxy_manual_validation() {
        let mut cfg = ProxyConfig {
            mode: ProxyMode::Manual,
            http_proxy: "proxy.example.com:8080".into(),
            ..Default::default()
        };
        assert!(cfg.validate_manual().is_ok(), "BL2517: valid manual proxy must pass");

        cfg.http_proxy = "no-port-here".into();
        assert!(cfg.validate_manual().is_err(), "BL2517: missing port must fail");

        cfg.http_proxy = "host:notanumber".into();
        assert!(cfg.validate_manual().is_err(), "BL2517: invalid port must fail");

        cfg.http_proxy = String::new();
        cfg.socks_proxy = String::new();
        assert!(cfg.validate_manual().is_err(), "BL2517: empty manual config must fail");

        // Non-manual mode skips validation.
        cfg.mode = ProxyMode::None;
        assert!(cfg.validate_manual().is_ok(), "BL2517: None mode skips manual validation");
    }

    #[test]
    fn bl2517_bytes_display_formatting() {
        assert_eq!(VpnConnection::bytes_display(500, 200), "↓500 B ↑200 B");
        assert_eq!(VpnConnection::bytes_display(1024, 2048), "↓1.0 KiB ↑2.0 KiB");
        assert_eq!(
            VpnConnection::bytes_display(5 * 1024 * 1024, 1024 * 1024 * 1024),
            "↓5.0 MiB ↑1.00 GiB"
        );
    }

    #[test]
    fn bl2517_protocol_detection_from_filename_and_content() {
        assert_eq!(
            VpnProtocol::detect("vpn.ovpn", ""),
            Some(VpnProtocol::OpenVpn),
            "BL2517: .ovpn extension → OpenVPN"
        );
        assert_eq!(
            VpnProtocol::detect("wg.conf", "[Interface]\nPrivateKey = x"),
            Some(VpnProtocol::WireGuard),
            "BL2517: .conf with [Interface] → WireGuard"
        );
        assert_eq!(
            VpnProtocol::detect("unknown.txt", "client\nremote host 1194\ndev tun"),
            Some(VpnProtocol::OpenVpn),
            "BL2517: content-based OpenVPN detection"
        );
        assert_eq!(
            VpnProtocol::detect("unknown.txt", "[Interface]\nPrivateKey = x"),
            Some(VpnProtocol::WireGuard),
            "BL2517: content-based WireGuard detection"
        );
        assert_eq!(
            VpnProtocol::detect("random.txt", "nothing useful"),
            None,
            "BL2517: unrecognised content returns None"
        );
    }

    #[test]
    fn bl2517_fake_vpn_connections_round_trip() {
        let conn = import_vpn_config("test.conf", SAMPLE_WIREGUARD_CONF).unwrap();
        install_fake_vpn_connections(vec![conn.clone()]);
        let got = get_vpn_connections();
        assert_eq!(got.len(), 1, "BL2517: fake connections installed");
        assert_eq!(got[0].name, conn.name);
        assert_eq!(got[0].protocol, conn.protocol);
        remove_fake_vpn_connections();
        assert!(get_vpn_connections().is_empty(), "BL2517: cleared after remove");
    }

    #[test]
    fn bl2517_fake_proxy_config_round_trip() {
        let cfg = ProxyConfig {
            mode: ProxyMode::Manual,
            http_proxy: "proxy.test:3128".into(),
            ..Default::default()
        };
        install_fake_proxy_config(cfg.clone());
        let got = get_proxy_config();
        assert_eq!(got.mode, ProxyMode::Manual);
        assert_eq!(got.http_proxy, "proxy.test:3128");
        remove_fake_proxy_config();
        assert_eq!(get_proxy_config().mode, ProxyMode::None, "BL2517: default after clear");
    }
}

/// BL3098: VPN import for .nmconnection and .pcf files with preview and error handling.
#[cfg(test)]
mod bl3098_tests {
    use super::*;

    const SAMPLE_NMCONNECTION: &str = "\
[connection]
id=Corporate VPN
type=vpn
uuid=12345678-1234-1234-1234-123456789abc

[vpn]
service-type=org.freedesktop.NetworkManager.openvpn
gateway=vpn.corp.example.com
cert=/etc/ssl/certs/client.pem
password-flags=0
";

    const SAMPLE_PCF: &str = "\
[main]
Description=Office IPSec Tunnel
Host=gateway.office.example.com
GroupPwd=enc:AABBCCDD
EnableLocalLAN=0
";

    #[test]
    fn bl3098_nmconnection_import_parses_name_and_protocol() {
        let conn = import_vpn_config("corp.nmconnection", SAMPLE_NMCONNECTION)
            .expect("BL3098: must parse valid .nmconnection");
        assert_eq!(conn.name, "Corporate VPN", "BL3098: name from id= field");
        assert_eq!(conn.protocol, VpnProtocol::NmConnection);
        assert_eq!(conn.state, TunnelState::Disconnected);
    }

    #[test]
    fn bl3098_pcf_import_parses_name_and_protocol() {
        let conn = import_vpn_config("office.pcf", SAMPLE_PCF)
            .expect("BL3098: must parse valid .pcf");
        assert_eq!(conn.name, "Office IPSec Tunnel", "BL3098: name from Description=");
        assert_eq!(conn.protocol, VpnProtocol::Pcf);
        assert_eq!(conn.state, TunnelState::Disconnected);
    }

    #[test]
    fn bl3098_preview_openvpn_extracts_server_and_auth() {
        let ovpn = "\
# Name = Test VPN
client
dev tun
remote vpn.test.example.com 1194
auth-user-pass
";
        let preview = preview_vpn_config("test.ovpn", ovpn).expect("BL3098: preview valid ovpn");
        assert_eq!(preview.server, "vpn.test.example.com", "BL3098: server from remote directive");
        assert_eq!(preview.protocol, VpnProtocol::OpenVpn);
        assert_eq!(preview.auth_type, "Password", "BL3098: auth-user-pass → Password");
        assert_eq!(preview.name, "Test VPN");
    }

    #[test]
    fn bl3098_preview_nmconnection_extracts_gateway_and_cert_auth() {
        let preview = preview_vpn_config("corp.nmconnection", SAMPLE_NMCONNECTION)
            .expect("BL3098: preview valid nmconnection");
        assert_eq!(preview.server, "vpn.corp.example.com", "BL3098: gateway from [vpn] section");
        assert_eq!(preview.protocol, VpnProtocol::NmConnection);
        assert_eq!(preview.auth_type, "Certificate", "BL3098: cert= → Certificate auth");
        assert_eq!(preview.name, "Corporate VPN");
    }

    #[test]
    fn bl3098_preview_pcf_extracts_host_and_psk_auth() {
        let preview = preview_vpn_config("office.pcf", SAMPLE_PCF)
            .expect("BL3098: preview valid pcf");
        assert_eq!(preview.server, "gateway.office.example.com", "BL3098: Host= field");
        assert_eq!(preview.protocol, VpnProtocol::Pcf);
        assert_eq!(preview.auth_type, "PSK", "BL3098: GroupPwd → PSK auth");
        assert_eq!(preview.name, "Office IPSec Tunnel");
    }

    #[test]
    fn bl3098_corrupt_file_returns_error_for_unsupported_format() {
        let result = import_vpn_config("random.xyz", "this is not a vpn config at all");
        assert!(result.is_err(), "BL3098: unsupported format must return Err");
        let err = result.unwrap_err();
        assert!(
            err.contains("Unsupported VPN config format"),
            "BL3098: error must mention unsupported format: {}",
            err
        );
    }

    #[test]
    fn bl3098_corrupt_nmconnection_missing_connection_section_rejected() {
        let bad = "[vpn]\ngateway=x\n";
        let result = parse_nmconnection_config("bad.nmconnection", bad);
        assert!(result.is_err(), "BL3098: missing [connection] must fail");
        assert!(result.unwrap_err().contains("[connection]"));
    }

    #[test]
    fn bl3098_corrupt_pcf_missing_main_section_rejected() {
        let bad = "Host=something\n";
        let result = parse_pcf_config("bad.pcf", bad);
        assert!(result.is_err(), "BL3098: missing [main] must fail");
        assert!(result.unwrap_err().contains("[main]"));
    }

    #[test]
    fn bl3098_protocol_detection_nmconnection_by_extension_and_content() {
        assert_eq!(
            VpnProtocol::detect("vpn.nmconnection", ""),
            Some(VpnProtocol::NmConnection),
            "BL3098: .nmconnection extension detected"
        );
        assert_eq!(
            VpnProtocol::detect("unknown.txt", "[connection]\ntype=vpn\n"),
            Some(VpnProtocol::NmConnection),
            "BL3098: content-based NmConnection detection"
        );
    }

    #[test]
    fn bl3098_protocol_detection_pcf_by_extension_and_content() {
        assert_eq!(
            VpnProtocol::detect("vpn.pcf", ""),
            Some(VpnProtocol::Pcf),
            "BL3098: .pcf extension detected"
        );
        assert_eq!(
            VpnProtocol::detect("unknown.txt", "[main]\nHost=gw.example.com\n"),
            Some(VpnProtocol::Pcf),
            "BL3098: content-based PCF detection"
        );
    }

    #[test]
    fn bl3098_preview_rejects_unsupported_format_with_error() {
        let result = preview_vpn_config("data.csv", "a,b,c\n1,2,3");
        assert!(result.is_err(), "BL3098: preview of unsupported format must fail");
        assert!(
            result.unwrap_err().contains("Unsupported VPN config format"),
            "BL3098: error message mentions unsupported format"
        );
    }
}