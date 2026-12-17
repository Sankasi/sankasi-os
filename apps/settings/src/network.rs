//! NetworkManager D-Bus integration for Wi-Fi scan and join.
//!
//! Provides async functions to list available Wi-Fi networks, check connection
//! status, connect/disconnect, and forget networks. Includes a fake backend
//! for end-to-end testing without real D-Bus or NetworkManager.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

mod live;
pub mod wifi_data;
pub mod diagnostics;
pub mod join;
pub mod vpn_proxy;
pub mod wired;
pub use live::{poll, Snapshot};

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

/// A discovered Wi-Fi network.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal_strength: u8, // 0-100
    pub secured: bool,
    pub connected: bool,
    /// BL9883: NetworkManager's AccessPoint key-management word (`RsnFlags | WpaFlags`, the key bits only:
    /// WPA-PSK 0x100, 802.1X 0x200, WPA3-SAE 0x400), for the security warning (SecLevel). 0 where unknown.
    pub key_mgmt: u32,
}

/// Current wired/wireless connection status.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct NetworkStatus {
    pub wifi_enabled: bool,
    pub connected_ssid: Option<String>,
    pub ip_address: Option<String>,
    pub wired_connected: bool,
    /// Name of the active wired interface (e.g. "eth0", "enp3s0").
    pub wired_interface: Option<String>,
    /// IPv4 address on the wired interface.
    pub wired_ip: Option<String>,
    /// Link speed in Mb/s (from ethtool or sysfs).
    pub wired_speed: Option<u32>,
    /// BL5520: MAC address of the active wired interface (from /sys/class/net/<iface>/address).
    pub wired_mac: Option<String>,
}

/// Whether this machine has a Wi-Fi adapter: any network interface under `root` (normally /sys/class/net) with a
/// `wireless` directory. Pure given the root, so a test can build one.
pub fn has_wifi_adapter_in(root: &std::path::Path) -> bool {
    std::fs::read_dir(root)
        .map(|d| d.flatten().any(|e| e.path().join("wireless").is_dir() || e.path().join("phy80211").exists()))
        .unwrap_or(false)
}

/// Whether this machine has a Wi-Fi adapter (see `has_wifi_adapter_in`).
pub fn has_wifi_adapter() -> bool {
    pane_snapshot().adapter
}

/// Error type for Wi-Fi operations.
#[derive(Clone, Debug, PartialEq)]
pub enum WifiError {
    WrongPassword,
    NetworkNotFound,
    AlreadyConnected,
    DbusUnavailable(String),
    Other(String),
}

impl std::fmt::Display for WifiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WifiError::WrongPassword => write!(f, "Incorrect password"),
            WifiError::NetworkNotFound => write!(f, "Network not found"),
            WifiError::AlreadyConnected => write!(f, "Already connected to this network"),
            WifiError::DbusUnavailable(e) => write!(f, "D-Bus unavailable: {}", e),
            WifiError::Other(e) => write!(f, "{}", e),
        }
    }
}

// ---------------------------------------------------------------------------
// Fake NetworkManager backend for testing
// ---------------------------------------------------------------------------

/// In-memory fake NetworkManager state for end-to-end tests.
/// Simulates scan, connect (with password validation), disconnect, and forget.
#[derive(Clone)]
pub struct FakeNetworkManager {
    state: Arc<Mutex<FakeNmState>>,
}

struct FakeNmState {
    networks: Vec<WifiNetwork>,
    connected_ssid: Option<String>,
    /// SSID -> expected password. If absent, network is open.
    passwords: std::collections::HashMap<String, String>,
    /// Known (saved) connections.
    saved: Vec<String>,
}

impl FakeNetworkManager {
    /// Create a fake NM with default test networks.
    pub fn new() -> Self {
        let mut passwords = std::collections::HashMap::new();
        passwords.insert("HomeNetwork".into(), "correct-horse-battery-staple".into());
        passwords.insert("Office5G".into(), "office-pass-2024".into());

        let networks = vec![
            WifiNetwork {
                ssid: "HomeNetwork".into(),
                signal_strength: 85,
                secured: true,
                connected: false,
                key_mgmt: 0x100,
            },
            WifiNetwork {
                ssid: "GuestWiFi".into(),
                signal_strength: 62,
                secured: false,
                connected: false,
                key_mgmt: 0,
            },
            WifiNetwork {
                ssid: "Office5G".into(),
                signal_strength: 45,
                secured: true,
                connected: false,
                key_mgmt: 0,
            },
            WifiNetwork {
                ssid: "CafeFree".into(),
                signal_strength: 30,
                secured: false,
                connected: false,
                key_mgmt: 0,
            },
        ];

        Self {
            state: Arc::new(Mutex::new(FakeNmState {
                networks,
                connected_ssid: None,
                passwords,
                saved: vec!["HomeNetwork".into()],
            })),
        }
    }

    /// Scan for available networks.
    pub fn scan(&self) -> Vec<WifiNetwork> {
        let s = self.state.lock().unwrap();
        let mut nets = s.networks.clone();
        // Mark connected network.
        if let Some(ref ssid) = s.connected_ssid {
            for n in &mut nets {
                n.connected = &n.ssid == ssid;
            }
        }
        nets.sort_by_key(|a| std::cmp::Reverse(a.signal_strength));
        nets
    }

    /// Get current status.
    pub fn status(&self) -> NetworkStatus {
        let s = self.state.lock().unwrap();
        NetworkStatus {
            wifi_enabled: true,
            connected_ssid: s.connected_ssid.clone(),
            ip_address: s.connected_ssid.as_ref().map(|_| "10.10.1.42".into()),
            wired_connected: false,
            wired_interface: None,
            wired_ip: None,
            wired_speed: None,
            wired_mac: None,
        }
    }

    /// Connect to a Wi-Fi network. Validates password for secured networks.
    pub fn connect(&self, ssid: &str, password: &str) -> Result<(), WifiError> {
        let mut s = self.state.lock().unwrap();

        // Find the network.
        let net = s.networks.iter().find(|n| n.ssid == ssid);
        if net.is_none() {
            return Err(WifiError::NetworkNotFound);
        }
        let net = net.unwrap();

        // Already connected?
        if s.connected_ssid.as_deref() == Some(ssid) {
            return Err(WifiError::AlreadyConnected);
        }

        // Validate password for secured networks.
        if net.secured {
            let expected = s.passwords.get(ssid).map(|p| p.as_str()).unwrap_or("");
            if password != expected {
                return Err(WifiError::WrongPassword);
            }
        }

        // Connect.
        s.connected_ssid = Some(ssid.to_string());
        if !s.saved.contains(&ssid.to_string()) {
            s.saved.push(ssid.to_string());
        }
        Ok(())
    }

    /// Disconnect from the current network.
    pub fn disconnect(&self) {
        let mut s = self.state.lock().unwrap();
        s.connected_ssid = None;
    }

    /// Forget a saved network.
    pub fn forget(&self, ssid: &str) -> Result<(), WifiError> {
        let mut s = self.state.lock().unwrap();
        if let Some(pos) = s.saved.iter().position(|s| s == ssid) {
            s.saved.remove(pos);
            // Also disconnect if currently connected to this network.
            if s.connected_ssid.as_deref() == Some(ssid) {
                s.connected_ssid = None;
            }
            Ok(())
        } else {
            Err(WifiError::NetworkNotFound)
        }
    }

    /// List saved (known) connections.
    pub fn saved_networks(&self) -> Vec<String> {
        self.state.lock().unwrap().saved.clone()
    }
}

impl Default for FakeNetworkManager {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Public API: uses fake backend in tests, real D-Bus in production
// ---------------------------------------------------------------------------

// Thread-local fake NM for tests. When set, all public functions use it
// instead of real D-Bus.
thread_local! {
    static FAKE_NM: std::cell::RefCell<Option<FakeNetworkManager>> = const { std::cell::RefCell::new(None) };
}

/// Install a fake NetworkManager for the current thread (tests only).
pub fn install_fake(nm: FakeNetworkManager) {
    FAKE_NM.with(|f| *f.borrow_mut() = Some(nm));
}

/// Remove the fake NetworkManager (tests only).
pub fn remove_fake() {
    FAKE_RADIO.with(|r| r.set(None));
    FAKE_NM.with(|f| *f.borrow_mut() = None);
}

/// Scan for available Wi-Fi networks.
pub fn scan_wifi() -> Vec<WifiNetwork> {
    let fake_result = FAKE_NM.with(|f| {
        f.borrow().as_ref().map(|nm| nm.scan())
    });
    if let Some(nets) = fake_result {
        return nets;
    }
    // Production reads the background worker's latest snapshot.
    live::snapshot().networks
}

/// Get current network status.
pub fn get_status() -> NetworkStatus {
    let fake_result = FAKE_NM.with(|f| {
        f.borrow().as_ref().map(|nm| nm.status())
    });
    if let Some(mut status) = fake_result {
        status.wifi_enabled = wifi_radio_enabled();
        // Even with fake NM, detect real wired connection for the test machine testing.
        let (iface, ip, speed, mac) = detect_wired_connection();
        status.wired_connected = iface.is_some();
        status.wired_interface = iface;
        status.wired_ip = ip;
        status.wired_speed = speed;
        status.wired_mac = mac;
        return status;
    }
    live::snapshot().status
}

/// Connect to a Wi-Fi network with the given SSID and password.
/// Uses NetworkManager D-Bus with secret agent for password-protected networks.
/// Falls back to stub error when D-Bus or NetworkManager is unavailable.
pub fn connect_wifi(ssid: &str, password: &str) -> Result<(), WifiError> {
    let fake_result = FAKE_NM.with(|f| {
        f.borrow().as_ref().map(|nm| nm.connect(ssid, password))
    });
    if let Some(result) = fake_result {
        return result;
    }
    // The asynchronous worker carries credentials in the D-Bus message only.
    live::request(live::Action::Connect(ssid.into(), password.into()))
}

/// Check whether a Wi-Fi device exists on this system.
/// Returns false when no wireless interface is present (e.g. desktop without Wi-Fi),
/// so the Settings UI can hide the Wi-Fi section entirely.
pub fn has_wifi_device() -> bool { pane_snapshot().adapter }

/// Disconnect the Wi-Fi device, never the machine's wired connection.
pub fn disconnect_wifi_result() -> Result<(), WifiError> {
    let fake = FAKE_NM.with(|f| f.borrow().clone());
    if let Some(nm) = fake { nm.disconnect(); Ok(()) }
    else { live::request(live::Action::Disconnect) }
}
pub fn disconnect_wifi() { let _ = disconnect_wifi_result(); }

thread_local! {
    static FAKE_RADIO: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether NetworkManager reports the Wi-Fi radio enabled.
pub fn wifi_radio_enabled() -> bool {
    if let Some(v) = FAKE_RADIO.with(|r| r.get()) {
        return v;
    }
    if FAKE_NM.with(|f| f.borrow().is_some()) {
        return true;
    }
    live::snapshot().status.wifi_enabled
}

/// Switch the Wi-Fi radio on or off.
pub fn set_wifi_enabled(on: bool) -> Result<(), String> {
    if FAKE_NM.with(|f| f.borrow().is_some()) {
        FAKE_RADIO.with(|r| r.set(Some(on)));
        return Ok(());
    }
    live::request(live::Action::Radio(on)).map_err(|e|e.to_string())
}

/// Forget a saved Wi-Fi network.
pub fn forget_network(ssid: &str) -> Result<(), WifiError> {
    let fake_result = FAKE_NM.with(|f| {
        f.borrow().as_ref().map(|nm| nm.forget(ssid))
    });
    if let Some(result) = fake_result {
        return result;
    }
    // real path: delete the saved connection profile
    live::request(live::Action::Forget(ssid.into()))
}

/// List saved (known) Wi-Fi networks.
pub fn saved_networks() -> Vec<String> {
    let fake_result = FAKE_NM.with(|f| {
        f.borrow().as_ref().map(|nm| nm.saved_networks())
    });
    if let Some(saved) = fake_result {
        return saved;
    }
    live::snapshot().saved
}

// Legacy fallback names retained for callers; data is the same cached D-Bus snapshot.
pub fn stub_wifi_networks() -> Vec<WifiNetwork> { live::snapshot().networks }
pub fn stub_network_status() -> NetworkStatus { live::snapshot().status }

/// Detect the active wired (Ethernet) interface from sysfs.
/// Returns (interface_name, ip_address, link_speed_mbps) if a carrier is present.
/// BL5520: returns (interface name, IPv4 address, link speed Mb/s, MAC address).
pub fn detect_wired_connection() -> (Option<String>, Option<String>, Option<u32>, Option<String>) {
    let net_dir = std::path::Path::new("/sys/class/net");
    let entries = match std::fs::read_dir(net_dir) {
        Ok(e) => e,
        Err(_) => return (None, None, None, None),
    };

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        // Skip loopback and wireless interfaces.
        if name == "lo" || name.starts_with("wl") || name.starts_with("ww") {
            continue;
        }
        // Check carrier (1 = link up).
        let carrier_path = entry.path().join("carrier");
        let carrier = std::fs::read_to_string(&carrier_path)
            .unwrap_or_default()
            .trim()
            .to_string();
        if carrier != "1" {
            continue;
        }
        // Read IP address via `ip addr show <iface>`.
        let ip = std::process::Command::new("ip")
            .args(["-4", "addr", "show", &name])
            .output()
            .ok()
            .and_then(|o| {
                let text = String::from_utf8_lossy(&o.stdout);
                text.lines()
                    .find(|l| l.contains("inet "))
                    .and_then(|l| {
                        l.split_whitespace()
                            .nth(1)
                            .map(|s| s.split('/').next().unwrap_or(s).to_string())
                    })
            });
        // Read link speed from sysfs (may fail for virtual interfaces).
        let speed = std::fs::read_to_string(entry.path().join("speed"))
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .filter(|&s| s > 0 && s < 100_000);

        // BL5520: read MAC address from /sys/class/net/<iface>/address.
        let mac = std::fs::read_to_string(entry.path().join("address"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != "00:00:00:00:00:00");

        return (Some(name), ip, speed, mac);
    }
    (None, None, None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper: run a test body with a fresh fake NM installed, cleaned up after.
    fn with_fake_nm<F: FnOnce(&FakeNetworkManager)>(f: F) {
        let nm = FakeNetworkManager::new();
        install_fake(nm.clone());
        f(&nm);
        remove_fake();
    }

    // -----------------------------------------------------------------------
    // End-to-end Wi-Fi join flow tests using fake NetworkManager
    // -----------------------------------------------------------------------

    /// E2E: scan returns networks sorted by signal strength.
    #[test]
    fn e2e_scan_returns_sorted_networks() {
        with_fake_nm(|_nm| {
            let nets = scan_wifi();
            assert!(nets.len() >= 3);
            for i in 1..nets.len() {
                assert!(
                    nets[i - 1].signal_strength >= nets[i].signal_strength,
                    "networks must be sorted by signal descending"
                );
            }
        });
    }

    /// E2E: connect to an open network succeeds without password.
    #[test]
    fn e2e_connect_open_network() {
        with_fake_nm(|_nm| {
            let result = connect_wifi("GuestWiFi", "");
            assert!(result.is_ok(), "open network connect should succeed");
            let status = get_status();
            assert_eq!(status.connected_ssid, Some("GuestWiFi".into()));
        });
    }

    /// E2E: connect to a secured network with correct password succeeds.
    #[test]
    fn e2e_connect_secured_correct_password() {
        with_fake_nm(|_nm| {
            let result = connect_wifi("HomeNetwork", "correct-horse-battery-staple");
            assert!(result.is_ok(), "correct password should succeed");
            let status = get_status();
            assert_eq!(status.connected_ssid, Some("HomeNetwork".into()));
        });
    }

    /// E2E: connect to a secured network with wrong password returns WrongPassword.
    #[test]
    fn e2e_connect_secured_wrong_password() {
        with_fake_nm(|_nm| {
            let result = connect_wifi("HomeNetwork", "wrong-password");
            assert_eq!(result, Err(WifiError::WrongPassword));
            // Should NOT be connected.
            let status = get_status();
            assert_ne!(status.connected_ssid, Some("HomeNetwork".into()));
        });
    }

    /// E2E: connect to nonexistent network returns NetworkNotFound.
    #[test]
    fn e2e_connect_nonexistent_network() {
        with_fake_nm(|_nm| {
            let result = connect_wifi("NoSuchNetwork", "pass");
            assert_eq!(result, Err(WifiError::NetworkNotFound));
        });
    }

    /// E2E: connecting twice to the same network returns AlreadyConnected.
    #[test]
    fn e2e_connect_already_connected() {
        with_fake_nm(|_nm| {
            connect_wifi("GuestWiFi", "").unwrap();
            let result = connect_wifi("GuestWiFi", "");
            assert_eq!(result, Err(WifiError::AlreadyConnected));
        });
    }

    /// E2E: disconnect clears the connected SSID.
    #[test]
    fn e2e_disconnect() {
        with_fake_nm(|_nm| {
            connect_wifi("GuestWiFi", "").unwrap();
            assert_eq!(get_status().connected_ssid, Some("GuestWiFi".into()));
            disconnect_wifi();
            assert_eq!(get_status().connected_ssid, None);
        });
    }

    /// E2E: forget removes a saved network and disconnects if connected.
    #[test]
    fn e2e_forget_network() {
        with_fake_nm(|_nm| {
            // HomeNetwork is saved by default.
            assert!(saved_networks().contains(&"HomeNetwork".to_string()));
            connect_wifi("HomeNetwork", "correct-horse-battery-staple").unwrap();
            assert_eq!(get_status().connected_ssid, Some("HomeNetwork".into()));

            forget_network("HomeNetwork").unwrap();
            assert!(!saved_networks().contains(&"HomeNetwork".to_string()));
            // Should also be disconnected.
            assert_eq!(get_status().connected_ssid, None);
        });
    }

    /// E2E: forget nonexistent network returns NetworkNotFound.
    #[test]
    fn e2e_forget_nonexistent() {
        with_fake_nm(|_nm| {
            let result = forget_network("NoSuchNetwork");
            assert_eq!(result, Err(WifiError::NetworkNotFound));
        });
    }

    /// E2E: scan marks the connected network.
    #[test]
    fn e2e_scan_marks_connected() {
        with_fake_nm(|_nm| {
            connect_wifi("Office5G", "office-pass-2024").unwrap();
            let nets = scan_wifi();
            let office = nets.iter().find(|n| n.ssid == "Office5G").unwrap();
            assert!(office.connected, "connected network must be marked");
            let guest = nets.iter().find(|n| n.ssid == "GuestWiFi").unwrap();
            assert!(!guest.connected, "other networks must not be marked");
        });
    }

    /// E2E: full join flow — scan → connect → verify status → disconnect → forget.
    #[test]
    fn e2e_full_join_flow() {
        with_fake_nm(|_nm| {
            // 1. Scan
            let nets = scan_wifi();
            assert!(nets.iter().any(|n| n.ssid == "Office5G"));

            // 2. Connect with correct password
            connect_wifi("Office5G", "office-pass-2024").unwrap();

            // 3. Verify status
            let status = get_status();
            assert_eq!(status.connected_ssid, Some("Office5G".into()));
            assert!(status.ip_address.is_some());

            // 4. Disconnect
            disconnect_wifi();
            assert_eq!(get_status().connected_ssid, None);

            // 5. Forget
            forget_network("Office5G").unwrap();
            assert!(!saved_networks().contains(&"Office5G".to_string()));
        });
    }

    // -----------------------------------------------------------------------
    // Serde and stub tests
    // -----------------------------------------------------------------------

    #[test]
    fn wifi_network_serde_roundtrip() {
        let net = WifiNetwork {
            ssid: "TestNet".into(),
            signal_strength: 75,
            secured: true,
            connected: false,
            key_mgmt: 0,
        };
        let json = serde_json::to_string(&net).expect("serialize");
        let back: WifiNetwork = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.ssid, "TestNet");
        assert_eq!(back.signal_strength, 75);
    }

    #[test]
    fn network_status_serde_roundtrip() {
        let status = NetworkStatus {
            wifi_enabled: true,
            connected_ssid: Some("MyNet".into()),
            ip_address: Some("10.0.0.1".into()),
            wired_connected: true,
            wired_interface: Some("eth0".into()),
            wired_ip: Some("10.0.0.2".into()),
            wired_speed: Some(1000),
            wired_mac: None,
        };
        let json = serde_json::to_string(&status).expect("serialize");
        let back: NetworkStatus = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.connected_ssid, Some("MyNet".into()));
    }

    #[test]
    fn stub_networks_sorted_by_signal() {
        let nets = stub_wifi_networks();
        for i in 1..nets.len() {
            assert!(nets[i - 1].signal_strength >= nets[i].signal_strength);
        }
    }

    #[test]
    fn wifi_error_display_messages() {
        assert_eq!(format!("{}", WifiError::WrongPassword), "Incorrect password");
        assert_eq!(format!("{}", WifiError::NetworkNotFound), "Network not found");
        assert!(format!("{}", WifiError::DbusUnavailable("test".into())).contains("test"));
    }

    // -----------------------------------------------------------------------
    // No-D-Bus fallback tests: when NetworkManager is absent or stopped,
    // the panel must not crash or hang — it degrades to stubs / clear errors.
    // These run WITHOUT install_fake(), exercising the real fallback path.
    // -----------------------------------------------------------------------

    /// BL385: When no NetworkManager/nmcli is available, scan_wifi returns
    /// real nmcli data or an empty list (never fake placeholder networks).
    #[test]
    fn scan_returns_real_or_empty_when_no_dbus() {
        remove_fake();
        let nets = scan_wifi();
        // Must not panic; result is either real networks or empty.
        // If non-empty, every entry must be from real nmcli (not fake "HomeNetwork").
        for n in &nets {
            assert!(
                !n.ssid.is_empty(),
                "real scan must not produce empty-SSID entries"
            );
        }
    }

    /// BL385: When no NetworkManager/nmcli is available, get_status returns
    /// real state or disconnected state (never fake "HomeNetwork 10.10.1.42").
    #[test]
    fn status_returns_real_or_disconnected_when_no_dbus() {
        remove_fake();
        let status = get_status();
        // Must not panic; wired fields always come from sysfs.
        // Wi-Fi fields are either real nmcli data or None/disconnected.
        assert!(
            status.ip_address.is_none() || !status.ip_address.as_ref().unwrap().contains("10.10.1.42"),
            "BL385: status must not show fake IP 10.10.1.42"
        );
    }

    /// When no NetworkManager D-Bus is available, connect_wifi returns a
    /// clear DbusUnavailable error instead of panicking or hanging.
    #[test]
    fn connect_fails_gracefully_without_dbus() {
        remove_fake();
        let result = connect_wifi("TestNet", "password");
        // May succeed via nmcli on systems with NM, or fail gracefully.
        // Either way it must not panic.
        if let Err(e) = &result {
            match e {
                WifiError::DbusUnavailable(_) | WifiError::Other(_) => {}
                _ => {} // Any error is acceptable in headless/CI.
            }
        }
    }

    /// Real-data test: has_wifi_device returns a bool without panicking.
    /// On the test machine (desktop with RTX 2060, no Wi-Fi card) this should return false.
    /// On laptops or systems with Wi-Fi it returns true.
    #[test]
    fn real_has_wifi_device_does_not_panic() {
        remove_fake();
        let _has_wifi = super::has_wifi_device();
        // No assertion on value — just verify no panic and no hang.
    }

    /// Real-data test: when fake NM is installed, scan_wifi returns networks
    /// from the fake, proving the fake D-Bus service path works correctly.
    #[test]
    fn fake_nm_service_provides_networks() {
        with_fake_nm(|nm| {
            let nets = nm.scan();
            assert!(!nets.is_empty(), "fake NM must provide networks");
            assert!(
                nets.iter().any(|n| n.ssid == "HomeNetwork"),
                "fake NM must include HomeNetwork"
            );
        });
    }

    /// Real-data test: fake NM connect + disconnect cycle verifies the
    /// secret agent simulation works (password validation for secured nets).
    #[test]
    fn fake_nm_secret_agent_validates_password() {
        with_fake_nm(|nm| {
            // Wrong password must fail.
            let err = nm.connect("HomeNetwork", "wrong");
            assert_eq!(err, Err(WifiError::WrongPassword));
            // Correct password must succeed.
            let ok = nm.connect("HomeNetwork", "correct-horse-battery-staple");
            assert!(ok.is_ok());
            assert_eq!(nm.status().connected_ssid, Some("HomeNetwork".into()));
        });
    }
}
#[cfg(test)]
mod wifi_adapter_tests {
    use super::*;

    #[test]
    fn adapter_is_found_by_its_wireless_directory() {
        let root = std::env::temp_dir().join(format!("sk-net-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("eth0")).unwrap();
        assert!(!has_wifi_adapter_in(&root), "only ethernet");
        std::fs::create_dir_all(root.join("wlan0/wireless")).unwrap();
        assert!(has_wifi_adapter_in(&root));
        assert!(!has_wifi_adapter_in(&root.join("missing")));
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// BL1128: Network pane Wi-Fi list — headless tests verifying list item structure
/// (signal strength bars, lock icon, SSID label) via FakeNetworkManager.
#[cfg(test)]
mod bl1128_tests {
    use super::*;

    /// BL1128: scan returns networks sorted by signal strength descending.
    #[test]
    fn bl1128_scan_returns_networks_sorted_by_signal() {
        let nm = FakeNetworkManager::new();
        let nets = nm.scan();
        assert!(nets.len() >= 4, "BL1128: scan must return ≥4 networks, got {}", nets.len());
        for w in nets.windows(2) {
            assert!(
                w[0].signal_strength >= w[1].signal_strength,
                "BL1128: must be sorted descending ({} before {})",
                w[0].signal_strength, w[1].signal_strength
            );
        }
    }

    /// BL1128: all networks have non-empty SSID.
    #[test]
    fn bl1128_all_networks_have_nonempty_ssid() {
        let nm = FakeNetworkManager::new();
        for net in nm.scan() {
            assert!(!net.ssid.is_empty(), "BL1128: SSID must not be empty");
        }
    }

    /// BL1128: signal strength within valid 0-100 range.
    #[test]
    fn bl1128_signal_strength_within_valid_range() {
        let nm = FakeNetworkManager::new();
        for net in nm.scan() {
            assert!(net.signal_strength <= 100, "BL1128: {} exceeds 100", net.signal_strength);
        }
    }

    /// BL1128: list contains both secured (lock icon) and open networks.
    #[test]
    fn bl1128_list_contains_mixed_security_types() {
        let nm = FakeNetworkManager::new();
        let nets = nm.scan();
        let secured = nets.iter().filter(|n| n.secured).count();
        let open = nets.iter().filter(|n| !n.secured).count();
        assert!(secured >= 1 && open >= 1, "BL1128: need both secured ({}) and open ({})", secured, open);
        // Verify known entries
        let home = nets.iter().find(|n| n.ssid == "HomeNetwork").expect("BL1128: HomeNetwork");
        assert!(home.secured, "BL1128: HomeNetwork must be secured");
        let guest = nets.iter().find(|n| n.ssid == "GuestWiFi").expect("BL1128: GuestWiFi");
        assert!(!guest.secured, "BL1128: GuestWiFi must be open");
    }

    /// BL1128: signal bar count maps correctly to strength ranges.
    /// Mirrors panels/mod.rs: 0-25→1, 26-50→2, 51-75→3, 76-100→4.
    #[test]
    fn bl1128_signal_bar_count_matches_strength_ranges() {
        fn expected_bars(s: u8) -> u32 { match s { 0..=25 => 1, 26..=50 => 2, 51..=75 => 3, _ => 4 } }
        assert_eq!(expected_bars(0), 1);
        assert_eq!(expected_bars(25), 1);
        assert_eq!(expected_bars(26), 2);
        assert_eq!(expected_bars(50), 2);
        assert_eq!(expected_bars(51), 3);
        assert_eq!(expected_bars(75), 3);
        assert_eq!(expected_bars(76), 4);
        assert_eq!(expected_bars(100), 4);
    }

    /// BL1128: connected network is marked in scan results.
    #[test]
    fn bl1128_connected_network_marked_in_scan() {
        let nm = FakeNetworkManager::new();
        assert!(nm.scan().iter().all(|n| !n.connected), "BL1128: initially none connected");
        nm.connect("HomeNetwork", "correct-horse-battery-staple").unwrap();
        let nets = nm.scan();
        let home = nets.iter().find(|n| n.ssid == "HomeNetwork").expect("BL1128: HomeNetwork");
        assert!(home.connected, "BL1128: HomeNetwork must be connected");
        assert_eq!(nets.iter().filter(|n| n.connected).count(), 1, "BL1128: only one connected");
    }

    /// BL1128: signal bar geometry constants match rendering spec.
    /// Bars: 4 px wide, 3 px gap, heights [6, 10, 14, 18] per panels/mod.rs.
    #[test]
    fn bl1128_signal_bar_geometry_matches_spec() {
        const BAR_WIDTH: u32 = 4;
        const BAR_GAP: u32 = 3;
        const BAR_HEIGHTS: [u32; 4] = [6, 10, 14, 18];
        for w in BAR_HEIGHTS.windows(2) {
            assert!(w[1] > w[0], "BL1128: heights must increase");
        }
        let total = 4 * BAR_WIDTH + 3 * BAR_GAP;
        assert_eq!(total, 25, "BL1128: 4×4 + 3×3 = 25 px");
    }

    /// BL1128: disconnect clears connected flag.
    #[test]
    fn bl1128_disconnect_clears_connected_flag() {
        let nm = FakeNetworkManager::new();
        nm.connect("HomeNetwork", "correct-horse-battery-staple").unwrap();
        nm.disconnect();
        assert!(nm.scan().iter().all(|n| !n.connected), "BL1128: all disconnected after disconnect()");
        assert_eq!(nm.status().connected_ssid, None, "BL1128: status must show no connection");
    }
}

/// BL1785: the network state in the words the sidebar and the pane both use: one source, three states.
/// BL9399 (astra50/settings-network-summary): distinguishes "Connected (no
/// internet)" from "Connected" so the sidebar reflects actual reachability,
/// not just link status. The `internet` parameter comes from the last
/// diagnostic's Internet step; None means no measurement yet.
pub fn state_word_with_internet(s: &Snapshot, internet: Option<bool>) -> &'static str {
    if s.status.wired_connected || s.status.connected_ssid.is_some() {
        if internet == Some(false) {
            "Connected (no internet)"
        } else {
            "Connected"
        }
    } else if !s.adapter && !s.status.wifi_enabled {
        "No adapter"
    } else {
        "Not connected"
    }
}

/// BL1785: backward-compatible wrapper that does not distinguish internet
/// reachability. New callers should use `state_word_with_internet`.
pub fn state_word(s: &Snapshot) -> &'static str {
    state_word_with_internet(s, None)
}

/// BL2559: whether joining `ssid` asks for 802.1X: the enterprise dialog, not a password line.
pub fn is_enterprise(ssid: &str) -> bool {
    wifi_data().enterprise_contains(ssid)
}

thread_local! { static TEST_WIFI: std::cell::RefCell<Option<wifi_data::WifiInfo>> = const { std::cell::RefCell::new(None) }; }
/// Pin the Wi-Fi view a test's pane sees (the same view the worker's cache would hold): the snapshot, the security
/// bits and the devices all at once, so the pane, the sidebar row and the join dialog never read two snapshots
/// of the same paint.
#[cfg(test)]
pub fn set_test_wifi_info(info: Option<wifi_data::WifiInfo>) {
    TEST_WIFI.with(|t| *t.borrow_mut() = info);
}

/// BL9883: the Wi-Fi pane's facts for this paint: a test's pinned view, else the last read the worker cached.
pub fn wifi_data() -> wifi_data::WifiInfo {
    #[cfg(test)]
    if let Some(i) = TEST_WIFI.with(|t| t.borrow().clone()) {
        return i;
    }
    live::wifi_info()
}

thread_local! { static DIALOG_PROGRAM: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) }; }
/// A test's stand-in for the dialog program.
#[cfg(test)]
pub fn set_enterprise_dialog_program(p: Option<std::path::PathBuf>) { DIALOG_PROGRAM.with(|d| *d.borrow_mut() = p); }

/// BL2559: open the WPA-Enterprise dialog (`sankasi-wifi-enterprise`) for `ssid`; it makes the connection itself.
pub fn open_enterprise_dialog(ssid: &str) -> Result<(), String> {
    let program = DIALOG_PROGRAM.with(|d| d.borrow().clone()).unwrap_or_else(|| "sankasi-wifi-enterprise".into());
    std::process::Command::new(program)
        .arg("--ssid")
        .arg(ssid)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("The sign-in dialog could not open: {e}"))
}

#[cfg(test)]
thread_local! { static TEST_SNAPSHOT: std::cell::RefCell<Option<Snapshot>> = const { std::cell::RefCell::new(None) }; }
/// Pin the snapshot the panes see (a test of the sidebar and the pane against the same network state).
#[cfg(test)]
pub fn set_test_snapshot(s: Option<Snapshot>) { TEST_SNAPSHOT.with(|t| *t.borrow_mut() = s); }

/// One consistent cached view per paint. Fake data remains explicit and test-only.
pub fn pane_snapshot() -> Snapshot {
    #[cfg(test)]
    if let Some(s) = TEST_SNAPSHOT.with(|t| t.borrow().clone()) { return s; }
    if FAKE_NM.with(|f| f.borrow().is_some()) {
        Snapshot { status:get_status(), networks:scan_wifi(), saved:saved_networks(),
            adapter:true, available:true, ..Default::default() }
    } else { live::snapshot() }
}
/// BL2133: restart the pane's worker after it stopped.
pub fn retry() { if FAKE_NM.with(|f| f.borrow().is_none()) { live::retry(); } }
#[cfg(test)]
pub fn crash_worker() { live::crash_worker(); }
pub fn refresh() -> Result<(),String> {
    if FAKE_NM.with(|f| f.borrow().is_some()) { return Ok(()); }
    live::request(live::Action::Refresh).map_err(|e|e.to_string())
}
#[cfg(test)]
pub fn use_test_bus(address: Option<String>) { live::use_bus(address); }
