//! BL9660 (pc5audit/settings-network-state, P0): the Airplane mode and Wi-Fi switches and the
//! connection label follow the actual radio state; toggling them independently leaves the controls,
//! the label and the explanatory text agreeing with the resulting state.
//!
//! The airplane side runs against stand-ins: `SANKASI_RFKILL_DEVICE` points at a file of kernel
//! rfkill events (the crate's documented test seam) and `SANKASI_AIRPLANE_STATE` at the session's
//! memory file, so the toggles really flip radios and really come back.

use super::wifi_connected_label;
use crate::network::NetworkStatus;
use sankasi_network::airplane::{Event, Radio, OP_ADD};
use std::sync::{Mutex, OnceLock};

/// These tests own the two environment seams while they run; one at a time.
fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner())
}

struct Seams {
    _dir: tempfile::TempDir,
}

impl Seams {
    /// A machine whose radios are Wi-Fi and Bluetooth, both present and unblocked; no Airplane memory.
    fn new() -> Seams {
        let dir = tempfile::tempdir().unwrap();
        let device = dir.path().join("rfkill");
        let mut bytes = Vec::new();
        for r in [Radio::Wifi, Radio::Bluetooth] {
            bytes.extend_from_slice(&Event { idx: 1, kind: r.rfkill_type(), op: OP_ADD, soft: 0, hard: 0 }.encode());
        }
        std::fs::write(&device, bytes).unwrap();
        std::env::set_var("SANKASI_RFKILL_DEVICE", &device);
        std::env::set_var("SANKASI_AIRPLANE_STATE", dir.path().join("airplane.json"));
        Seams { _dir: dir }
    }

    /// The rfkill stand-in's Wi-Fi entry, soft-blocked or not (what a desktop switch flip writes).
    fn wifi_blocked(&self, blocked: bool) {
        let dir = self._dir.path();
        let device = dir.join("rfkill");
        let mut bytes = std::fs::read(&device).unwrap();
        for chunk in bytes.as_chunks_mut::<8>().0 {
            if chunk[4] == Radio::Wifi.rfkill_type() && chunk[5] == OP_ADD {
                chunk[6] = blocked as u8;
            }
        }
        std::fs::write(&device, bytes).unwrap();
    }
}

impl Drop for Seams {
    fn drop(&mut self) {
        std::env::remove_var("SANKASI_RFKILL_DEVICE");
        std::env::remove_var("SANKASI_AIRPLANE_STATE");
    }
}

fn status(wifi_enabled: bool, ssid: Option<&str>) -> NetworkStatus {
    NetworkStatus {
        wifi_enabled,
        connected_ssid: ssid.map(str::to_string),
        ip_address: None,
        wired_connected: false,
        wired_interface: None,
        wired_ip: None,
        wired_speed: None,
        wired_mac: None,
    }
}

/// The connection label: bound to the switch and the Airplane state, never to a stale SSID.
#[test]
fn bl9660_connection_label_follows_the_switches() {
    let _lock = env_lock();
    // Airplane off: the SSID as it is.
    {
        let s = status(true, Some("HomeNet"));
        assert_eq!(super::wifi_connected_label(&s), "HomeNet");
    }
    // Airplane on, Wi-Fi re-enabled: the exception is explicit (BL9712's row, BL9660's ask).
    {
        let seams = Seams::new();
        let airplane = sankasi_network::airplane::Airplane::system();
        let mut dev = sankasi_network::airplane::RfkillDevice::system();
        airplane.enable(&mut dev).unwrap();
        assert!(crate::network::diagnostics::airplane_mode::is_on());
        // the Wi-Fi switch back on while Airplane mode is on
        seams.wifi_blocked(false);
        let s = status(true, Some("HomeNet"));
        assert_eq!(super::wifi_connected_label(&s), "HomeNet — re-enabled during Airplane mode");
        // and the airplane card's own explanation says the same
        let why = crate::network::diagnostics::airplane_mode::explanation();
        assert!(why.contains("Wi-Fi re-enabled during Airplane mode"), "{why}");
    }
    // Wi-Fi switch off: no connection exists — a stale SSID in the snapshot does not survive the binding.
    {
        let s = status(false, Some("HomeNet"));
        assert_eq!(super::wifi_connected_label(&s), "Not connected");
    }
    // Nothing connected: "Not connected" either way.
    {
        let s = status(true, None);
        assert_eq!(super::wifi_connected_label(&s), "Not connected");
    }
}

/// Toggling Airplane mode really flips the radios and back, independently of the Wi-Fi switch:
/// on blocks what was on and remembers it; off restores exactly those; a re-enable in between is
/// seen as the exception.
#[test]
fn bl9660_airplane_toggle_flips_the_radios_and_back_independently() {
    let _lock = env_lock();
    let seams = Seams::new();
    use crate::network::diagnostics::airplane_mode as am;
    assert!(!am::is_on(), "a fresh session starts off");
    assert!(am::controllable(), "the machine's radios can be acted on");
    assert_eq!(am::explanation(), "Turns off Wi-Fi, Bluetooth");
    // on: every radio blocks
    assert_eq!(am::toggle(), Ok(true));
    assert!(am::is_on());
    assert_eq!(am::explanation(), "Turns off Wi-Fi, Bluetooth", "no exception while both are blocked");
    // the Wi-Fi switch flips Wi-Fi back on while Airplane mode stays on
    seams.wifi_blocked(false);
    assert!(am::explanation().contains("Wi-Fi re-enabled during Airplane mode"));
    assert_eq!(super::wifi_connected_label(&status(true, Some("HomeNet"))), "HomeNet — re-enabled during Airplane mode");
    // off: exactly the radios that were on when it went on come back (Wi-Fi was re-enabled by hand and stays on)
    assert_eq!(am::toggle(), Ok(false));
    assert!(!am::is_on());
    assert_eq!(super::wifi_connected_label(&status(true, Some("HomeNet"))), "HomeNet");
}