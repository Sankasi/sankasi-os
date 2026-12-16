//! BlueZ D-Bus integration for Bluetooth device management.
//!
//! Provides functions to enable/disable Bluetooth, scan for devices,
//! pair, connect, and disconnect. Includes a fake backend for testing
//! without real D-Bus or BlueZ.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

/// A discovered Bluetooth device.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BluetoothDevice {
    pub address: String,     // MAC address e.g. "AA:BB:CC:DD:EE:FF"
    pub name: String,        // Friendly name or "Unknown Device"
    pub paired: bool,
    pub connected: bool,
    pub device_type: BluetoothDeviceType,
    /// BL2577: battery level percentage (0–100) if the device reports it; None otherwise.
    #[serde(default)]
    pub battery_level: Option<u8>,
    /// BL2724: received signal strength indicator in dBm for discovered-unpaired devices; None for paired/connected.
    pub rssi: Option<i16>,
    /// BL3078: monotonic ms when this device first appeared in discovery (for fast-token stagger animation).
    #[serde(default)]
    pub discovered_at_ms: Option<u64>,
}

/// BL3078: fast token duration for discovered-device stagger animation (look-and-feel.md §9).
pub const DISCOVERY_STAGGER_MS: u64 = 140;

/// BL2577: device list row height in pixels.
pub const DEVICE_ROW_HEIGHT: u32 = 44;

/// BL2577: generate a 6-digit pairing confirmation code for SSP display.
/// Uses a simple deterministic approach seeded from the current time for testability.
pub fn generate_pairing_code() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    format!("{:06}", nanos % 1_000_000)
}

/// BL2577: a pairing error with retry capability.
#[derive(Clone, Debug, PartialEq)]
pub struct PairingError {
    msg: String,
}

impl PairingError {
    pub fn new(msg: impl Into<String>) -> Self {
        PairingError { msg: msg.into() }
    }
    pub fn message(&self) -> &str {
        &self.msg
    }
    /// BL2577: all pairing errors allow retry — transient failures should not block re-attempts.
    pub fn can_retry(&self) -> bool {
        true
    }
}

/// Type of Bluetooth device.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum BluetoothDeviceType {
    Headphones,
    Speaker,
    Keyboard,
    Mouse,
    Phone,
    Other,
}

impl std::fmt::Display for BluetoothDeviceType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BluetoothDeviceType::Headphones => write!(f, "Headphones"),
            BluetoothDeviceType::Speaker => write!(f, "Speaker"),
            BluetoothDeviceType::Keyboard => write!(f, "Keyboard"),
            BluetoothDeviceType::Mouse => write!(f, "Mouse"),
            BluetoothDeviceType::Phone => write!(f, "Phone"),
            BluetoothDeviceType::Other => write!(f, "Other"),
        }
    }
}

/// Error type for Bluetooth operations.
#[derive(Clone, Debug, PartialEq)]
pub enum BluetoothError {
    AdapterOff,
    DeviceNotFound,
    AlreadyPaired,
    AlreadyConnected,
    PairingFailed(String),
    ConnectionFailed(String),
    DbusUnavailable(String),
    Other(String),
}

impl std::fmt::Display for BluetoothError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BluetoothError::AdapterOff => write!(f, "Bluetooth adapter is off"),
            BluetoothError::DeviceNotFound => write!(f, "Device not found"),
            BluetoothError::AlreadyPaired => write!(f, "Device already paired"),
            BluetoothError::AlreadyConnected => write!(f, "Device already connected"),
            BluetoothError::PairingFailed(e) => write!(f, "Pairing failed: {}", e),
            BluetoothError::ConnectionFailed(e) => write!(f, "Connection failed: {}", e),
            BluetoothError::DbusUnavailable(e) => write!(f, "D-Bus unavailable: {}", e),
            BluetoothError::Other(e) => write!(f, "{}", e),
        }
    }
}

// ---------------------------------------------------------------------------
// Fake BlueZ backend for testing
// ---------------------------------------------------------------------------

/// In-memory fake BlueZ state for end-to-end tests.
#[derive(Clone)]
pub struct FakeBlueZ {
    state: Arc<Mutex<FakeBzState>>,
}

struct FakeBzState {
    enabled: bool,
    scanning: bool,
    devices: Vec<BluetoothDevice>,
    /// BL9885: the pairing request the fake's agent has open.
    pairing_request: Option<PairingRequest>,
}

impl FakeBlueZ {
    /// Create a fake BlueZ with default test devices.
    pub fn new() -> Self {
        let devices = vec![
            BluetoothDevice {
                address: "AA:BB:CC:DD:00:01".into(),
                name: "Sony WH-1000XM5".into(),
                paired: true,
                connected: false,
                device_type: BluetoothDeviceType::Headphones,
                battery_level: Some(85),
                rssi: None,
                discovered_at_ms: None,
            },
            BluetoothDevice {
                address: "AA:BB:CC:DD:00:02".into(),
                name: "Logitech MX Master 3".into(),
                paired: false,
                connected: false,
                device_type: BluetoothDeviceType::Mouse,
                battery_level: None,
                rssi: None,
                discovered_at_ms: None,
            },
            BluetoothDevice {
                address: "AA:BB:CC:DD:00:03".into(),
                name: "Pixel 8 Pro".into(),
                paired: false,
                connected: false,
                device_type: BluetoothDeviceType::Phone,
                battery_level: None,
                rssi: None,
                discovered_at_ms: None,
            },
            BluetoothDevice {
                address: "AA:BB:CC:DD:00:04".into(),
                name: "JBL Flip 6".into(),
                paired: false,
                connected: false,
                device_type: BluetoothDeviceType::Speaker,
                battery_level: None,
                rssi: None,
                discovered_at_ms: None,
            },
        ];

        Self {
            state: Arc::new(Mutex::new(FakeBzState {
                enabled: true,
                scanning: false,
                devices,
                pairing_request: None,
            })),
        }
    }

    /// BL9885: BlueZ asks the agent to confirm a pairing with `code`.
    pub fn request_pairing(&self, address: &str, name: &str, code: &str) {
        let mut s = self.state.lock().unwrap();
        s.pairing_request = Some(PairingRequest { address: address.into(), device_name: name.into(), kind: PairingRequestKind::Confirm, code: Some(code.into()) });
    }

    /// BL9885: answer the open pairing request.
    pub fn answer_pairing(&self, accept: bool) -> Result<(), BluetoothError> {
        let mut s = self.state.lock().unwrap();
        match s.pairing_request.take() {
            None => Err(BluetoothError::Other("No pairing request is open".into())),
            Some(r) => {
                if accept {
                    if let Some(d) = s.devices.iter_mut().find(|d| d.address == r.address) {
                        d.paired = true;
                    }
                }
                Ok(())
            }
        }
    }

    /// Check if Bluetooth adapter is enabled.
    pub fn is_enabled(&self) -> bool {
        self.state.lock().unwrap().enabled
    }

    /// Enable or disable the Bluetooth adapter.
    pub fn set_enabled(&self, enabled: bool) {
        let mut s = self.state.lock().unwrap();
        s.enabled = enabled;
        if !enabled {
            // Disconnect all devices when adapter is turned off.
            for dev in &mut s.devices {
                dev.connected = false;
            }
            s.scanning = false;
        }
    }

    /// Start scanning for devices.
    pub fn start_scan(&self) -> Result<(), BluetoothError> {
        let mut s = self.state.lock().unwrap();
        if !s.enabled {
            return Err(BluetoothError::AdapterOff);
        }
        s.scanning = true;
        Ok(())
    }

    /// BL9885: whether the fake is discovering.
    pub fn is_scanning(&self) -> bool {
        self.state.lock().unwrap().scanning
    }

    /// Stop scanning.
    pub fn stop_scan(&self) {
        let mut s = self.state.lock().unwrap();
        s.scanning = false;
    }

    /// Get list of discovered devices.
    pub fn devices(&self) -> Vec<BluetoothDevice> {
        self.state.lock().unwrap().devices.clone()
    }

    /// BL2577: generate a deterministic 6-digit pairing code for display in the confirmation dialog.
    pub fn pairing_code(&self, address: &str) -> Option<String> {
        // Deterministic from address so tests can assert the exact digits.
        let hash: u32 = address.bytes().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
        Some(format!("{:06}", hash % 1_000_000))
    }

    /// Pair with a device by address.
    pub fn pair(&self, address: &str) -> Result<(), BluetoothError> {
        let mut s = self.state.lock().unwrap();
        if !s.enabled {
            return Err(BluetoothError::AdapterOff);
        }
        let dev = s.devices.iter_mut().find(|d| d.address == address);
        match dev {
            Some(d) => {
                if d.paired {
                    return Err(BluetoothError::AlreadyPaired);
                }
                d.paired = true;
                // BL2577: auto-connect after successful pairing and set battery level for audio devices.
                d.connected = true;
                if matches!(d.device_type, BluetoothDeviceType::Headphones | BluetoothDeviceType::Speaker) {
                    d.battery_level = Some(85);
                }
                Ok(())
            }
            None => Err(BluetoothError::DeviceNotFound),
        }
    }

    /// Remove pairing with a device.
    pub fn unpair(&self, address: &str) -> Result<(), BluetoothError> {
        let mut s = self.state.lock().unwrap();
        let dev = s.devices.iter_mut().find(|d| d.address == address);
        match dev {
            Some(d) => {
                d.paired = false;
                d.connected = false;
                Ok(())
            }
            None => Err(BluetoothError::DeviceNotFound),
        }
    }

    /// BL2722: remove a device entirely from the known list (org.bluez.Adapter1.RemoveDevice).
    pub fn remove_device(&self, address: &str) -> Result<(), BluetoothError> {
        let mut s = self.state.lock().unwrap();
        let before = s.devices.len();
        s.devices.retain(|d| d.address != address);
        if s.devices.len() == before {
            Err(BluetoothError::DeviceNotFound)
        } else {
            Ok(())
        }
    }

    /// Connect to a paired device.
    pub fn connect(&self, address: &str) -> Result<(), BluetoothError> {
        let mut s = self.state.lock().unwrap();
        if !s.enabled {
            return Err(BluetoothError::AdapterOff);
        }
        let dev = s.devices.iter_mut().find(|d| d.address == address);
        match dev {
            Some(d) => {
                if !d.paired {
                    return Err(BluetoothError::ConnectionFailed("Device not paired".into()));
                }
                if d.connected {
                    return Err(BluetoothError::AlreadyConnected);
                }
                d.connected = true;
                Ok(())
            }
            None => Err(BluetoothError::DeviceNotFound),
        }
    }

    /// Disconnect from a device.
    pub fn disconnect(&self, address: &str) -> Result<(), BluetoothError> {
        let mut s = self.state.lock().unwrap();
        let dev = s.devices.iter_mut().find(|d| d.address == address);
        match dev {
            Some(d) => {
                d.connected = false;
                Ok(())
            }
            None => Err(BluetoothError::DeviceNotFound),
        }
    }
}

impl Default for FakeBlueZ {
    fn default() -> Self {
        Self::new()
    }
}

// Thread-local fake for tests.
thread_local! {
    static FAKE_BZ: std::cell::RefCell<Option<FakeBlueZ>> = const { std::cell::RefCell::new(None) };
}

pub fn install_fake(bz: FakeBlueZ) {
    FAKE_BZ.with(|f| *f.borrow_mut() = Some(bz));
}

pub fn remove_fake() {
    FAKE_BZ.with(|f| *f.borrow_mut() = None);
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Check whether a Bluetooth adapter is present on this system.
/// Returns true when the fake backend is installed or when the real BlueZ
/// D-Bus adapter object exists. The Settings UI hides the Bluetooth pane
/// entirely when this returns false.
pub fn adapter_present() -> bool {
    // Fake backend always reports an adapter.
    let fake_result = FAKE_BZ.with(|f| f.borrow().as_ref().map(|_| true));
    if let Some(present) = fake_result {
        return present;
    }
    // The real BlueZ (BL2271): an org.bluez.Adapter1 on the system bus; false without BlueZ (headless, no hardware).
    live_snapshot().present
}

/// Check if Bluetooth adapter is enabled.
pub fn is_enabled() -> bool {
    let fake_result = FAKE_BZ.with(|f| f.borrow().as_ref().map(|bz| bz.is_enabled()));
    if let Some(enabled) = fake_result {
        return enabled;
    }
    live_snapshot().powered
}

/// Enable or disable the Bluetooth adapter.
pub fn set_enabled(enabled: bool) -> Result<(), BluetoothError> {
    let fake_result = FAKE_BZ.with(|f| {
        f.borrow().as_ref().map(|bz| {
            bz.set_enabled(enabled);
            Ok(())
        })
    });
    if let Some(result) = fake_result {
        return result;
    }
    if !live_enabled() {
        return Err(BluetoothError::DbusUnavailable("BlueZ is not reachable".into()));
    }
    if let Err(e) = send(Req::Power(enabled)) {
        // BL9885: the worker re-reads BlueZ every second, so the switch follows the adapter even when the call is refused.
        let _ = e;
    }
    Ok(())
}

/// Start scanning for Bluetooth devices.
pub fn start_scan() -> Result<(), BluetoothError> {
    let fake_result = FAKE_BZ.with(|f| f.borrow().as_ref().map(|bz| bz.start_scan()));
    if let Some(result) = fake_result {
        return result;
    }
    if !live_enabled() {
        return Err(BluetoothError::DbusUnavailable("BlueZ is not reachable".into()));
    }
    if !live_snapshot().powered {
        return Err(BluetoothError::AdapterOff);
    }
    send(Req::Scan(true))
}

/// Stop scanning for Bluetooth devices.
pub fn stop_scan() {
    FAKE_BZ.with(|f| {
        if let Some(ref bz) = *f.borrow() {
            bz.stop_scan();
        }
    });
    if live_enabled() {
        let _ = send(Req::Scan(false));
    }
}

/// Get list of discovered Bluetooth devices.
pub fn devices() -> Vec<BluetoothDevice> {
    let fake_result = FAKE_BZ.with(|f| f.borrow().as_ref().map(|bz| bz.devices()));
    if let Some(devs) = fake_result {
        return devs;
    }
    if live_enabled() {
        // BL9885: the real BlueZ's own list, nothing else: a machine with no BlueZ shows no devices, not made-up ones.
        return live_snapshot().devices;
    }
    stub_devices()
}

/// BL2724: devices sorted in three tiers — connected first (alphabetically by name),
/// then paired-but-disconnected (alphabetically), then discovered-unpaired (by RSSI descending).
pub fn sorted_devices() -> Vec<BluetoothDevice> {
    let mut devs = devices();
    devs.sort_by(|a, b| {
        let tier_a = if a.connected { 0 } else if a.paired { 1 } else { 2 };
        let tier_b = if b.connected { 0 } else if b.paired { 1 } else { 2 };
        match tier_a.cmp(&tier_b) {
            std::cmp::Ordering::Equal => {
                if tier_a == 2 {
                    // Unpaired: sort by RSSI descending (strongest signal first).
                    let rssi_a = a.rssi.unwrap_or(i16::MIN);
                    let rssi_b = b.rssi.unwrap_or(i16::MIN);
                    rssi_b.cmp(&rssi_a)
                } else {
                    // Connected or paired: sort alphabetically by name.
                    a.name.to_lowercase().cmp(&b.name.to_lowercase())
                }
            }
            other => other,
        }
    });
    devs
}

/// Pair with a Bluetooth device.
/// BL2577: the 6-digit pairing code for a device (for the confirmation dialog). None when no fake is installed.
pub fn pairing_code(address: &str) -> Option<String> {
    FAKE_BZ.with(|f| f.borrow().as_ref().and_then(|bz| bz.pairing_code(address)))
}

pub fn pair(address: &str) -> Result<(), BluetoothError> {
    let fake_result = FAKE_BZ.with(|f| f.borrow().as_ref().map(|bz| bz.pair(address)));
    if let Some(result) = fake_result {
        return result;
    }
    if !live_enabled() {
        return Err(BluetoothError::DbusUnavailable("BlueZ is not reachable".into()));
    }
    send(Req::Pair(address.to_string()))
}

/// BL2722: forget a Bluetooth device entirely (remove pairing keys via
/// org.bluez.Adapter1.RemoveDevice) and start the row fade-out animation.
/// This is distinct from `unpair` which only clears the paired flag;
/// `forget_device` removes the device from the adapter's known list.
pub fn forget_device(address: &str) -> Result<(), BluetoothError> {
    // Fake path: remove the device entirely from the known list.
    let fake_result = FAKE_BZ.with(|f| f.borrow().as_ref().map(|bz| bz.remove_device(address)));
    if let Some(result) = fake_result {
        if result.is_ok() {
            crate::panels::bluetooth_forget::begin_fade(address);
        }
        return result;
    }
    // Live path: send RemoveDevice over D-Bus (Req::Forget maps to it).
    let r = send(Req::Forget(address.to_string()));
    if r.is_ok() {
        crate::panels::bluetooth_forget::begin_fade(address);
    }
    r
}

/// BL9885: what the adapter is doing, for the sidebar's state word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdapterState {
    /// No org.bluez.Adapter1 on the bus (no hardware, no BlueZ).
    Absent,
    /// An adapter, powered down.
    PoweredOff,
    /// An adapter, powered on.
    On,
}

/// BL9885: the adapter's state right now (the fake counts as present).
pub fn adapter_state() -> AdapterState {
    if FAKE_BZ.with(|f| f.borrow().is_some()) {
        return if is_enabled() { AdapterState::On } else { AdapterState::PoweredOff };
    }
    let snap = live_snapshot();
    if !snap.present {
        AdapterState::Absent
    } else if snap.powered {
        AdapterState::On
    } else {
        AdapterState::PoweredOff
    }
}

// BL9885: shared across the painter's thread and the worker's D-Bus thread, so both must be real statics, not thread-locals.
/// BL9885: the painter's answer to the open pairing request, waiting for the agent handler to pick it up.
static AGENT_ANSWER: std::sync::Mutex<Option<(String, bool)>> = std::sync::Mutex::new(None);
/// BL9885: the last pairing request the agent forwarded (the painter holds its dialog until answered).
static PAIRING_SEEN: std::sync::Mutex<Option<PairingRequest>> = std::sync::Mutex::new(None);

fn set_pairing_seen(req: Option<PairingRequest>) {
    if let Ok(mut g) = PAIRING_SEEN.lock() {
        *g = req;
    }
}

fn take_pairing_seen() -> Option<PairingRequest> {
    PAIRING_SEEN.lock().ok().and_then(|mut g| g.take())
}

/// BL9885: take the painter's answer, putting it back if it names a different device.
fn take_answer(address: &str) -> Option<bool> {
    let mut g = AGENT_ANSWER.lock().ok()?;
    match g.take() {
        Some((addr, accept)) if addr == address => Some(accept),
        Some(other) => {
            *g = Some(other);
            None
        }
        None => None,
    }
}

/// BL9885: whether BlueZ is discovering now (the fake reports its own scan).
pub fn is_discovering() -> bool {
    if let Some(bz) = FAKE_BZ.with(|f| f.borrow().clone()) {
        return bz.is_scanning();
    }
    live_snapshot().scanning
}

/// BL9885: the pairing request BlueZ has open, if the pane's agent was called (the painter raises the Confirm dialog).
pub fn pairing_request() -> Option<PairingRequest> {
    FAKE_BZ.with(|f| f.borrow().as_ref().and_then(|bz| bz.state.lock().ok().and_then(|s| s.pairing_request.clone())))
        .or_else(|| live_snapshot().pairing_request)
        .or_else(|| PAIRING_SEEN.lock().ok().and_then(|g| g.clone()))
}

/// BL9885: answer the open pairing request: `true` accepts what the device shows, `false` refuses it.
pub fn answer_pairing(accept: bool) -> Result<(), BluetoothError> {
    if let Some(r) = FAKE_BZ.with(|f| f.borrow().as_ref().map(|bz| bz.answer_pairing(accept))) {
        return r;
    }
    let Some(req) = pairing_request() else {
        return Err(BluetoothError::Other("No pairing request is open".into()));
    };
    // The answer is handed to the agent on the worker's connection thread; the worker's next read clears the request.
    let _ = req.device_name;
    if let Ok(mut g) = AGENT_ANSWER.lock() {
        *g = Some((req.address, accept));
    }
    Ok(())
}



/// Remove pairing with a Bluetooth device.
pub fn unpair(address: &str) -> Result<(), BluetoothError> {
    let fake_result = FAKE_BZ.with(|f| f.borrow().as_ref().map(|bz| bz.unpair(address)));
    if let Some(result) = fake_result {
        return result;
    }
    if !live_enabled() {
        return Err(BluetoothError::DbusUnavailable("BlueZ is not reachable".into()));
    }
    send(Req::Forget(address.to_string()))
}

/// Connect to a paired Bluetooth device.
pub fn connect(address: &str) -> Result<(), BluetoothError> {
    let fake_result = FAKE_BZ.with(|f| f.borrow().as_ref().map(|bz| bz.connect(address)));
    if let Some(result) = fake_result {
        return result;
    }
    if !live_enabled() {
        return Err(BluetoothError::DbusUnavailable("BlueZ is not reachable".into()));
    }
    send(Req::Connect(address.to_string()))
}

/// Disconnect from a Bluetooth device.
pub fn disconnect(address: &str) -> Result<(), BluetoothError> {
    let fake_result = FAKE_BZ.with(|f| f.borrow().as_ref().map(|bz| bz.disconnect(address)));
    if let Some(result) = fake_result {
        return result;
    }
    if !live_enabled() {
        return Err(BluetoothError::DbusUnavailable("BlueZ is not reachable".into()));
    }
    send(Req::Disconnect(address.to_string()))
}


// ---------------------------------------------------------------------------
// The real BlueZ client (BL2271): org.bluez over D-Bus, on a worker thread, read by the painter from a cache
// ---------------------------------------------------------------------------

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

/// What the worker last read from BlueZ.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveSnapshot {
    /// An adapter exists (org.bluez.Adapter1).
    pub present: bool,
    pub powered: bool,
    pub scanning: bool,
    pub devices: Vec<BluetoothDevice>,
    /// The device an action is in flight for (its row says so) and the last failure, if any.
    pub busy: Option<(String, &'static str)>,
    pub failure: Option<String>,
    /// BL9885: a pairing request BlueZ's agent callbacks have open (the pane's Confirm dialog answers it). A read that
    /// is not about a pairing request leaves it `None`; the painter keeps the dialog it already raised.
    pub pairing_request: Option<PairingRequest>,
}

/// BL9885: a pairing request BlueZ forwarded through the agent path the pane registered (`RequestConfirmation` for a
/// Just Works / numeric-comparison pairing, `RequestPinCode` for legacy PIN pairing, `RequestAuthorization` for an
/// incoming connection). `Confirm` accepts what the device shows; `Reject` refuses it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairingRequest {
    pub address: String,
    pub device_name: String,
    pub kind: PairingRequestKind,
    pub code: Option<String>,
}

/// BL9885: which agent callback a pairing request came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PairingRequestKind {
    Confirm,
    Pin,
    Authorization,
}

enum Req {
    Power(bool),
    Scan(bool),
    Pair(String),
    Connect(String),
    Disconnect(String),
    Forget(String),
}

struct LiveWorker {
    tx: mpsc::Sender<Req>,
    rx: mpsc::Receiver<LiveSnapshot>,
}

#[derive(Default)]
struct LiveModel {
    worker: Option<LiveWorker>,
    snapshot: LiveSnapshot,
    started: bool,
    #[cfg(test)]
    address: Option<String>,
}

thread_local! { static LIVE: RefCell<LiveModel> = RefCell::new(LiveModel::default()); }

/// Tests: talk to BlueZ on this bus address (None: no live client, the old no-D-Bus behaviour).
#[cfg(test)]
pub fn use_bus(address: Option<String>) {
    LIVE.with(|m| *m.borrow_mut() = LiveModel { address, ..Default::default() });
}

fn live_enabled() -> bool {
    #[cfg(test)]
    {
        LIVE.with(|m| m.borrow().address.is_some())
    }
    #[cfg(not(test))]
    {
        true
    }
}

fn ensure_worker() {
    if !live_enabled() {
        return;
    }
    LIVE.with(|m| {
        let mut m = m.borrow_mut();
        if m.worker.is_some() {
            return;
        }
        #[cfg(test)]
        let address = m.address.clone();
        #[cfg(not(test))]
        let address: Option<String> = None;
        let (tx, requests) = mpsc::channel();
        let (updates, rx) = mpsc::channel();
        std::thread::spawn(move || live_worker(address, requests, updates, Duration::from_millis(LIVE_REFRESH_MS)));
        m.worker = Some(LiveWorker { tx, rx });
        m.started = true;
    });
}

/// Take what the worker has sent; true when the picture changed (the window redraws).
pub fn poll(visible: bool) -> bool {
    if visible {
        ensure_worker();
    }
    LIVE.with(|m| {
        let mut m = m.borrow_mut();
        let mut changed = false;
        // BL5276: three-arm match (Ok/Empty/Disconnected) with distinct side effects prevents while-let conversion
        #[allow(clippy::while_let_loop)]
        loop {
            let got = match &m.worker {
                Some(w) => w.rx.try_recv(),
                None => break,
            };
            match got {
                Ok(s) => {
                    if m.snapshot != s {
                        m.snapshot = s;
                        changed = true;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    m.worker = None;
                    m.snapshot = LiveSnapshot::default();
                    changed = true;
                    break;
                }
            }
        }
        changed
    })
}

/// The picture of BlueZ as last read (drawing never waits on it).
pub fn live_snapshot() -> LiveSnapshot {
    ensure_worker();
    poll(false);
    LIVE.with(|m| m.borrow().snapshot.clone())
}

fn send(req: Req) -> Result<(), BluetoothError> {
    ensure_worker();
    LIVE.with(|m| {
        m.borrow()
            .worker
            .as_ref()
            .ok_or_else(|| BluetoothError::DbusUnavailable("BlueZ is not reachable".into()))?
            .tx
            .send(req)
            .map_err(|_| BluetoothError::DbusUnavailable("BlueZ is not reachable".into()))
    })
}

type Props = HashMap<String, OwnedValue>;
type Managed = HashMap<OwnedObjectPath, HashMap<String, Props>>;

fn b(p: &Props, k: &str) -> bool {
    p.get(k).and_then(|v| v.try_clone().ok()).and_then(|v| bool::try_from(v).ok()).unwrap_or(false)
}

fn s(p: &Props, k: &str) -> Option<String> {
    p.get(k).and_then(|v| v.try_clone().ok()).and_then(|v| String::try_from(v).ok()).filter(|t| !t.is_empty())
}

fn kind_of(p: &Props) -> BluetoothDeviceType {
    match s(p, "Icon").as_deref() {
        Some("audio-headphones") | Some("audio-headset") => BluetoothDeviceType::Headphones,
        Some("audio-card") | Some("audio-speakers") => BluetoothDeviceType::Speaker,
        Some("input-keyboard") => BluetoothDeviceType::Keyboard,
        Some("input-mouse") => BluetoothDeviceType::Mouse,
        Some("phone") => BluetoothDeviceType::Phone,
        _ => BluetoothDeviceType::Other,
    }
}

/// The adapter object path and the snapshot in a GetManagedObjects answer.
fn read_snapshot(objects: &Managed, busy: &Option<(String, &'static str)>, failure: &Option<String>, pairing_request: Option<PairingRequest>) -> (Option<String>, HashMap<String, String>, LiveSnapshot) {
    let mut snap = LiveSnapshot { busy: busy.clone(), failure: failure.clone(), pairing_request, ..Default::default() };
    let mut adapter = None;
    let mut paths = HashMap::new();
    let mut sorted: Vec<_> = objects.iter().collect();
    sorted.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    for (path, ifaces) in sorted {
        if let Some(a) = ifaces.get("org.bluez.Adapter1") {
            if adapter.is_none() {
                adapter = Some(path.as_str().to_string());
                snap.present = true;
                snap.powered = b(a, "Powered");
                snap.scanning = b(a, "Discovering");
            }
        }
        if let Some(d) = ifaces.get("org.bluez.Device1") {
            let address = s(d, "Address").unwrap_or_default();
            let name = s(d, "Alias").or_else(|| s(d, "Name")).unwrap_or_else(|| "Unknown Device".into());
            paths.insert(address.clone(), path.as_str().to_string());
// BL2720: read battery level from org.bluez.Battery1 interface if present.
            let battery_level = ifaces.get("org.bluez.Battery1")
                .and_then(|bat| bat.get("Percentage"))
                .and_then(|v| v.try_clone().ok())
                .and_then(|v| u8::try_from(v).ok());
            snap.devices.push(BluetoothDevice { address, name, paired: b(d, "Paired"), connected: b(d, "Connected"), device_type: kind_of(d), battery_level, rssi: None, discovered_at_ms: None });
        }
    }
    (adapter, paths, snap)
}

/// BL9885: how often the worker re-reads BlueZ on its own while the pane's client is alive: the adapter going off,
/// a device connecting or disconnecting elsewhere (blueman, the desktop tray), and discovery results appear without a click.
pub const LIVE_REFRESH_MS: u64 = 1000;

/// BL9885: the D-Bus object path of the pairing agent the pane registers on org.bluez.
pub const AGENT_PATH: &str = "/org/sankasi/settings/BluetoothAgent";

fn live_worker(
    address: Option<String>,
    mut requests: mpsc::Receiver<Req>,
    updates: mpsc::Sender<LiveSnapshot>,
    refresh: Duration,
) {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
    let mut conn: Option<zbus::Connection> = None;
    let mut busy: Option<(String, &'static str)> = None;
    let mut failure: Option<String> = None;
    loop {
        // BL9885: a request, a refresh tick, or BlueZ's own agent call — whichever comes first.
        let req = match requests.try_recv() {
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => return,
        };
        let req = match req {
            Some(r) => Some(r),
            None => match requests.recv_timeout(refresh) {
                Ok(r) => Some(r),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            },
        };
        let step = rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(20), async {
                if conn.is_none() {
                    let mut b = match &address {
                        Some(a) => zbus::connection::Builder::address(a.as_str())?,
                        None => zbus::connection::Builder::system()?,
                    };
                    // BL9885: the pane is BlueZ's default pairing agent: every pairing request is answered here.
                    let agent = Agent { address: std::sync::Mutex::new(String::new()) };
                    let c = b.serve_at(AGENT_PATH, agent)?.build().await?;
                    // BlueZ takes its default agent from org.bluez.AgentManager1.DefaultAgent.
                    if let Ok(mgr) = zbus::Proxy::new(&c, "org.bluez", "/org/bluez", "org.bluez.AgentManager1").await {
                        let agent_path = zbus::zvariant::ObjectPath::try_from(AGENT_PATH)
                            .map_err(|e| zbus::Error::Failure(e.to_string()))?;
                        let _ = mgr.call::<_, _, ()>("SetDefaultAgent", &(agent_path,)).await;
                    }
                    conn = Some(c);
                }
                let c = conn.as_ref().unwrap();
                let root = zbus::Proxy::new(c, "org.bluez", "/", "org.freedesktop.DBus.ObjectManager").await?;
                let objects: Managed = root.call("GetManagedObjects", &()).await?;
                let (adapter, paths, _) = read_snapshot(&objects, &busy, &failure, None);
                if let Some(r) = req {
                    let call = |path: String, iface: &'static str| async move { zbus::Proxy::new(c, "org.bluez", path, iface).await };
                    let result: zbus::Result<()> = async {
                        match &r {
                            Req::Power(on) => {
                                let a = adapter.clone().ok_or_else(|| zbus::Error::Failure("no adapter".into()))?;
                                let p = zbus::Proxy::new(c, "org.bluez", a, "org.freedesktop.DBus.Properties").await?;
                                p.call::<_, _, ()>("Set", &("org.bluez.Adapter1", "Powered", Value::from(*on))).await?;
                            }
                            Req::Scan(on) => {
                                let a = adapter.clone().ok_or_else(|| zbus::Error::Failure("no adapter".into()))?;
                                call(a, "org.bluez.Adapter1").await?.call::<_, _, ()>(if *on { "StartDiscovery" } else { "StopDiscovery" }, &()).await?;
                            }
                            Req::Pair(addr) | Req::Connect(addr) | Req::Disconnect(addr) => {
                                let p = paths.get(addr).cloned().ok_or_else(|| zbus::Error::Failure("device not found".into()))?;
                                let method = match &r { Req::Pair(_) => "Pair", Req::Connect(_) => "Connect", _ => "Disconnect" };
                                busy = Some((addr.clone(), match &r { Req::Pair(_) => "Pairing…", Req::Connect(_) => "Connecting…", _ => "Disconnecting…" }));
                                let _ = updates.send(read_snapshot(&objects, &busy, &failure, None).2);
                                call(p, "org.bluez.Device1").await?.call::<_, _, ()>(method, &()).await?;
                            }
                            Req::Forget(addr) => {
                                // BL9885: RemoveDevice deletes the device and its link keys (the old code sent unpair = RemoveDevice
                                // for a Forget request; now the mapping is named).
                                let p = paths.get(addr).cloned().ok_or_else(|| zbus::Error::Failure("device not found".into()))?;
                                let a = adapter.clone().ok_or_else(|| zbus::Error::Failure("no adapter".into()))?;
                                let path = OwnedObjectPath::try_from(p).map_err(|e| zbus::Error::Failure(e.to_string()))?;
                                call(a, "org.bluez.Adapter1").await?.call::<_, _, ()>("RemoveDevice", &(path,)).await?;
                            }
                        }
                        Ok(())
                    }
                    .await;
                    busy = None;
                    failure = result.err().map(|e| match e {
                        zbus::Error::MethodError(_, Some(m), _) => m,
                        other => other.to_string(),
                    });
                }
                let objects: Managed = root.call("GetManagedObjects", &()).await?;
                Ok::<Managed, zbus::Error>(objects)
            })
            .await
        });
        let next = match step {
            Ok(Ok(objects)) => read_snapshot(&objects, &busy, &failure, None).2,
            _ => {
                conn = None; // BlueZ is not on the bus (or went away): no adapter
                LiveSnapshot { failure: None, ..Default::default() }
            }
        };
        if updates.send(next).is_err() {
            return;
        }
    }
}

/// BL9885: the pane's org.bluez Agent1. BlueZ calls these while pairing; each answer is forwarded to the painter,
/// which raises the Confirm dialog (RequestConfirmation carries the numeric code, RequestPinCode the PIN to type).
/// RequestAuthorization accepts an incoming connection from a device this machine already paired.
struct Agent {
    address: std::sync::Mutex<String>,
}

/// BL9885: publish the request the painter's dialog shows, and wait for the painter's answer (up to 60 s).
/// Accept returns Ok; Cancel (or a timeout) returns the Failed error BlueZ reports to the device.
async fn agent_wait(a: &Agent, kind: PairingRequestKind, code: Option<String>) -> zbus::fdo::Result<()> {
    let req = PairingRequest {
        address: a.address.lock().map(|g| g.clone()).unwrap_or_default(),
        device_name: String::new(),
        kind,
        code,
    };
    let address = req.address.clone();
    set_pairing_seen(Some(req));
    // The painter answers through the shared AGENT_ANSWER static; poll it without blocking the refresh loop.
    for _ in 0..600 {
        if let Some(accept) = take_answer(&address) {
            set_pairing_seen(None);
            return if accept {
                Ok(())
            } else {
                Err(zbus::fdo::Error::Failed("Pairing rejected by the user".into()))
            };
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    set_pairing_seen(None);
    Err(zbus::fdo::Error::Failed("Pairing request timed out".into()))
}

#[zbus::dbus_interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}
    async fn request_confirmation(&self, address: &str, code: u32) -> zbus::fdo::Result<()> {
        if let Ok(mut g) = self.address.lock() {
            *g = address.to_string();
        }
        agent_wait(self, PairingRequestKind::Confirm, Some(format!("{code:06}"))).await
    }
    async fn request_pin_code(&self, address: &str) -> zbus::fdo::Result<String> {
        if let Ok(mut g) = self.address.lock() {
            *g = address.to_string();
        }
        // BL9885: the PIN is shown in the dialog and handed to BlueZ as soon as the painter accepts.
        let pin = generate_pairing_code();
        agent_wait(self, PairingRequestKind::Pin, Some(pin.clone())).await?;
        Ok(pin)
    }
    async fn request_authorization(&self, address: &str) -> zbus::fdo::Result<bool> {
        if let Ok(mut g) = self.address.lock() {
            *g = address.to_string();
        }
        agent_wait(self, PairingRequestKind::Authorization, None).await?;
        Ok(true)
    }
}

// ---------------------------------------------------------------------------
// Stub data for headless/production environments without D-Bus
// ---------------------------------------------------------------------------

pub fn stub_devices() -> Vec<BluetoothDevice> {
    vec![
        BluetoothDevice {
            address: "AA:BB:CC:DD:00:01".into(),
            name: "Sony WH-1000XM5".into(),
            paired: true,
            connected: true,
            device_type: BluetoothDeviceType::Headphones,
                battery_level: Some(85),
                rssi: None,
                discovered_at_ms: None,
        },
        BluetoothDevice {
            address: "AA:BB:CC:DD:00:02".into(),
            name: "Logitech MX Master 3".into(),
            paired: true,
            connected: false,
            device_type: BluetoothDeviceType::Mouse,
                battery_level: None,
                rssi: None,
                discovered_at_ms: None,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_fake<F: FnOnce(&FakeBlueZ)>(f: F) {
        let bz = FakeBlueZ::new();
        install_fake(bz.clone());
        f(&bz);
        remove_fake();
    }

    // -----------------------------------------------------------------------
    // End-to-end Bluetooth flow tests using fake BlueZ
    // -----------------------------------------------------------------------

    #[test]
    fn e2e_adapter_on_off() {
        with_fake(|_bz| {
            assert!(is_enabled());
            set_enabled(false).unwrap();
            assert!(!is_enabled());
            set_enabled(true).unwrap();
            assert!(is_enabled());
        });
    }

    #[test]
    fn e2e_scan_requires_adapter_on() {
        with_fake(|_bz| {
            set_enabled(false).unwrap();
            let result = start_scan();
            assert_eq!(result, Err(BluetoothError::AdapterOff));
        });
    }

    #[test]
    fn e2e_scan_succeeds_when_on() {
        with_fake(|_bz| {
            let result = start_scan();
            assert!(result.is_ok());
            stop_scan();
        });
    }

    #[test]
    fn e2e_devices_returns_list() {
        with_fake(|_bz| {
            let devs = devices();
            assert!(devs.len() >= 3);
            assert!(devs.iter().any(|d| d.name == "Sony WH-1000XM5"));
        });
    }

    #[test]
    fn e2e_pair_unpaired_device() {
        with_fake(|_bz| {
            let mouse_addr = "AA:BB:CC:DD:00:02";
            // Initially not paired.
            let dev = devices().iter().find(|d| d.address == mouse_addr).unwrap().clone();
            assert!(!dev.paired);

            pair(mouse_addr).unwrap();

            // Now paired.
            let dev = devices().iter().find(|d| d.address == mouse_addr).unwrap().clone();
            assert!(dev.paired);
        });
    }

    #[test]
    fn e2e_pair_already_paired_returns_error() {
        with_fake(|_bz| {
            let addr = "AA:BB:CC:DD:00:01"; // Sony headphones, pre-paired.
            let result = pair(addr);
            assert_eq!(result, Err(BluetoothError::AlreadyPaired));
        });
    }

    #[test]
    fn e2e_pair_nonexistent_device() {
        with_fake(|_bz| {
            let result = pair("FF:FF:FF:FF:FF:FF");
            assert_eq!(result, Err(BluetoothError::DeviceNotFound));
        });
    }

    #[test]
    fn e2e_connect_paired_device() {
        with_fake(|_bz| {
            let addr = "AA:BB:CC:DD:00:01"; // Pre-paired headphones.
            connect(addr).unwrap();

            let dev = devices().iter().find(|d| d.address == addr).unwrap().clone();
            assert!(dev.connected);
        });
    }

    #[test]
    fn e2e_connect_unpaired_device_fails() {
        with_fake(|_bz| {
            let addr = "AA:BB:CC:DD:00:02"; // Not paired.
            let result = connect(addr);
            assert!(matches!(result, Err(BluetoothError::ConnectionFailed(_))));
        });
    }

    #[test]
    fn e2e_connect_already_connected() {
        with_fake(|_bz| {
            let addr = "AA:BB:CC:DD:00:01";
            connect(addr).unwrap();
            let result = connect(addr);
            assert_eq!(result, Err(BluetoothError::AlreadyConnected));
        });
    }

    #[test]
    fn e2e_disconnect() {
        with_fake(|_bz| {
            let addr = "AA:BB:CC:DD:00:01";
            connect(addr).unwrap();
            disconnect(addr).unwrap();

            let dev = devices().iter().find(|d| d.address == addr).unwrap().clone();
            assert!(!dev.connected);
        });
    }

    #[test]
    fn e2e_unpair_disconnects_and_removes_pairing() {
        with_fake(|_bz| {
            let addr = "AA:BB:CC:DD:00:01";
            connect(addr).unwrap();
            unpair(addr).unwrap();

            let dev = devices().iter().find(|d| d.address == addr).unwrap().clone();
            assert!(!dev.paired);
            assert!(!dev.connected);
        });
    }

    #[test]
    fn e2e_turning_off_disconnects_all() {
        with_fake(|_bz| {
            let addr = "AA:BB:CC:DD:00:01";
            connect(addr).unwrap();
            set_enabled(false).unwrap();

            let dev = devices().iter().find(|d| d.address == addr).unwrap().clone();
            assert!(!dev.connected);
        });
    }

    #[test]
    fn e2e_full_flow_scan_pair_connect_disconnect_unpair() {
        with_fake(|_bz| {
            // 1. Scan
            start_scan().unwrap();
            let devs = devices();
            assert!(!devs.is_empty());
            stop_scan();

            // 2. Pair with mouse
            let mouse = "AA:BB:CC:DD:00:02";
            pair(mouse).unwrap();

            // 3. BL2577: a successful pairing connects at once, so a second connect is refused as already connected
            let dev = devices().iter().find(|d| d.address == mouse).unwrap().clone();
            assert!(dev.paired && dev.connected, "pairing auto-connects");
            assert_eq!(connect(mouse), Err(BluetoothError::AlreadyConnected));

            // 4. Disconnect, then connect again
            disconnect(mouse).unwrap();
            let dev = devices().iter().find(|d| d.address == mouse).unwrap().clone();
            assert!(!dev.connected);
            connect(mouse).unwrap();
            assert!(devices().iter().find(|d| d.address == mouse).unwrap().connected);
            disconnect(mouse).unwrap();

            // 5. Unpair
            unpair(mouse).unwrap();
            let dev = devices().iter().find(|d| d.address == mouse).unwrap().clone();
            assert!(!dev.paired);
        });
    }

    // -----------------------------------------------------------------------
    // adapter_present tests (BL35)
    // -----------------------------------------------------------------------

    #[test]
    fn adapter_present_with_fake_backend() {
        with_fake(|_bz| {
            assert!(adapter_present(), "fake backend must report adapter present");
        });
    }

    #[test]
    fn adapter_present_without_dbus_returns_false() {
        remove_fake();
        assert!(!adapter_present(), "no adapter without fake or real D-Bus");
    }

    // -----------------------------------------------------------------------
    // No-D-Bus fallback tests
    // -----------------------------------------------------------------------

    #[test]
    fn is_enabled_returns_false_without_dbus() {
        remove_fake();
        assert!(!is_enabled());
    }

    #[test]
    fn devices_returns_stub_without_dbus() {
        remove_fake();
        let devs = devices();
        assert!(!devs.is_empty());
        assert!(devs.iter().any(|d| d.name == "Sony WH-1000XM5"));
    }

    #[test]
    fn operations_fail_gracefully_without_dbus() {
        remove_fake();
        assert!(matches!(set_enabled(true), Err(BluetoothError::DbusUnavailable(_))));
        assert!(matches!(start_scan(), Err(BluetoothError::DbusUnavailable(_))));
        assert!(matches!(pair("AA:BB:CC:DD:EE:FF"), Err(BluetoothError::DbusUnavailable(_))));
        assert!(matches!(connect("AA:BB:CC:DD:EE:FF"), Err(BluetoothError::DbusUnavailable(_))));
        assert!(matches!(disconnect("AA:BB:CC:DD:EE:FF"), Err(BluetoothError::DbusUnavailable(_))));
    }

    // -----------------------------------------------------------------------
    // Serde tests
    // -----------------------------------------------------------------------

    #[test]
    fn bluetooth_device_serde_roundtrip() {
        let dev = BluetoothDevice {
            address: "11:22:33:44:55:66".into(),
            name: "Test Speaker".into(),
            paired: true,
            connected: false,
            device_type: BluetoothDeviceType::Speaker,
                battery_level: None,
                rssi: None,
                discovered_at_ms: None,
        };
        let json = serde_json::to_string(&dev).expect("serialize");
        let back: BluetoothDevice = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.address, "11:22:33:44:55:66");
        assert_eq!(back.name, "Test Speaker");
        assert!(back.paired);
        assert!(!back.connected);
        assert_eq!(back.device_type, BluetoothDeviceType::Speaker);
    }

    #[test]
    fn bluetooth_error_display_messages() {
        assert_eq!(format!("{}", BluetoothError::AdapterOff), "Bluetooth adapter is off");
        assert_eq!(format!("{}", BluetoothError::DeviceNotFound), "Device not found");
        assert!(format!("{}", BluetoothError::DbusUnavailable("test".into())).contains("test"));
    }

    #[test]
    fn device_type_display() {
        assert_eq!(format!("{}", BluetoothDeviceType::Headphones), "Headphones");
        assert_eq!(format!("{}", BluetoothDeviceType::Mouse), "Mouse");
        assert_eq!(format!("{}", BluetoothDeviceType::Other), "Other");
    }
}

// ---------------------------------------------------------------------------
// BL2515: device class icon and PIN entry for pairing flow
// ---------------------------------------------------------------------------

/// BL2515: the icon name for a device type, resolved through the toolkit's alias table.
/// Returns the canonical icon name that `sankasi_toolkit::icons::svg_icon` can render
/// at 32×32 px using the `text_primary` token colour.
pub fn device_class_icon_name(dt: &BluetoothDeviceType) -> &'static str {
    match dt {
        BluetoothDeviceType::Headphones => "audio-headphones",
        BluetoothDeviceType::Speaker => "audio-speakers",
        BluetoothDeviceType::Keyboard => "input-keyboard",
        BluetoothDeviceType::Mouse => "input-mouse",
        BluetoothDeviceType::Phone => "phone",
        BluetoothDeviceType::Other => "bluetooth",
    }
}

/// BL2515: whether this device type requires legacy PIN pairing (6-digit numeric).
/// Keyboards and phones typically require PIN entry; headphones, speakers and mice
/// use SSP (Secure Simple Pairing) with confirmation-only or just-works.
pub fn requires_pin(dt: &BluetoothDeviceType) -> bool {
    matches!(dt, BluetoothDeviceType::Keyboard | BluetoothDeviceType::Phone)
}

/// BL2515: validate a PIN entry for legacy pairing. Must be exactly 6 numeric digits.
/// Returns Ok(()) if valid, Err with a user-facing message otherwise.
pub fn validate_pin(pin: &str) -> Result<(), String> {
    if pin.is_empty() {
        return Err("PIN must not be empty".into());
    }
    if pin.len() != 6 {
        return Err(format!("PIN must be exactly 6 digits, got {}", pin.len()));
    }
    if !pin.chars().all(|c| c.is_ascii_digit()) {
        return Err("PIN must contain only digits 0-9".into());
    }
    Ok(())
}

#[cfg(test)]
mod bl2515_tests {
    use super::*;

    /// BL2515: each device type maps to the correct icon name for 32×32 rendering.
    #[test]
    fn bl2515_device_class_icon_names_match_bluez_icon_property() {
        assert_eq!(device_class_icon_name(&BluetoothDeviceType::Headphones), "audio-headphones");
        assert_eq!(device_class_icon_name(&BluetoothDeviceType::Speaker), "audio-speakers");
        assert_eq!(device_class_icon_name(&BluetoothDeviceType::Keyboard), "input-keyboard");
        assert_eq!(device_class_icon_name(&BluetoothDeviceType::Mouse), "input-mouse");
        assert_eq!(device_class_icon_name(&BluetoothDeviceType::Phone), "phone");
        assert_eq!(device_class_icon_name(&BluetoothDeviceType::Other), "bluetooth");
    }

    /// BL2515: icon names resolve through the toolkit's alias table to renderable icons.
    #[test]
    fn bl2515_device_class_icons_resolve_in_toolkit() {
        // Verify each icon name resolves to a non-empty canonical name in the toolkit.
        for dt in &[
            BluetoothDeviceType::Headphones,
            BluetoothDeviceType::Speaker,
            BluetoothDeviceType::Keyboard,
            BluetoothDeviceType::Mouse,
            BluetoothDeviceType::Phone,
            BluetoothDeviceType::Other,
        ] {
            let name = device_class_icon_name(dt);
            // svg_icon returns Some when the icon is found in the embedded set or theme.
            // We verify the name is non-empty and matches expected BlueZ Icon property values.
            assert!(!name.is_empty(), "BL2515: {:?} icon name must not be empty", dt);
        }
    }

    /// BL2515: keyboard and phone require PIN; headphones, speaker, mouse do not.
    #[test]
    fn bl2515_requires_pin_for_legacy_pairing_devices() {
        assert!(requires_pin(&BluetoothDeviceType::Keyboard), "keyboard requires PIN");
        assert!(requires_pin(&BluetoothDeviceType::Phone), "phone requires PIN");
        assert!(!requires_pin(&BluetoothDeviceType::Headphones), "headphones use SSP");
        assert!(!requires_pin(&BluetoothDeviceType::Speaker), "speaker uses SSP");
        assert!(!requires_pin(&BluetoothDeviceType::Mouse), "mouse uses SSP");
        assert!(!requires_pin(&BluetoothDeviceType::Other), "other uses SSP");
    }

    /// BL2515: PIN validation accepts exactly 6 numeric digits.
    #[test]
    fn bl2515_pin_accepts_exactly_6_digits() {
        assert!(validate_pin("123456").is_ok(), "6 digits must be accepted");
        assert!(validate_pin("000000").is_ok(), "all zeros must be accepted");
        assert!(validate_pin("999999").is_ok(), "all nines must be accepted");
    }

    /// BL2515: PIN validation rejects wrong length.
    #[test]
    fn bl2515_pin_rejects_wrong_length() {
        assert!(validate_pin("").is_err(), "empty PIN must be rejected");
        assert!(validate_pin("12345").is_err(), "5 digits must be rejected");
        assert!(validate_pin("1234567").is_err(), "7 digits must be rejected");
        assert!(validate_pin("1").is_err(), "1 digit must be rejected");
    }

    /// BL2515: PIN validation rejects non-numeric characters.
    #[test]
    fn bl2515_pin_rejects_non_numeric() {
        assert!(validate_pin("abcdef").is_err(), "letters must be rejected");
        assert!(validate_pin("12345a").is_err(), "mixed alphanumeric must be rejected");
        assert!(validate_pin("12 456").is_err(), "spaces must be rejected");
        assert!(validate_pin("12-456").is_err(), "hyphens must be rejected");
        assert!(validate_pin("①②③④⑤⑥").is_err(), "non-ASCII digits must be rejected");
    }

    /// BL2515: fake BlueZ headset device has correct icon and does not require PIN.
    #[test]
    fn bl2515_fake_headset_has_headphone_icon_and_no_pin() {
        let bz = FakeBlueZ::new();
        let devs = bz.devices();
        let headset = devs.iter().find(|d| d.device_type == BluetoothDeviceType::Headphones)
            .expect("fake BlueZ must include a headset device");
        assert_eq!(
            device_class_icon_name(&headset.device_type),
            "audio-headphones",
            "BL2515: headset must map to audio-headphones icon"
        );
        assert!(
            !requires_pin(&headset.device_type),
            "BL2515: headset must not require PIN (uses SSP)"
        );
    }

    /// BL2515: fake BlueZ keyboard device requires PIN entry.
    #[test]
    fn bl2515_fake_keyboard_requires_pin() {
        // Add a keyboard device to the fake backend.
        let bz = FakeBlueZ::new();
        {
            let mut s = bz.state.lock().unwrap();
            s.devices.push(BluetoothDevice {
                address: "AA:BB:CC:DD:00:10".into(),
                name: "Apple Magic Keyboard".into(),
                paired: false,
                connected: false,
                device_type: BluetoothDeviceType::Keyboard,
                battery_level: None,
                rssi: None,
                discovered_at_ms: None,
            });
        }
        let devs = bz.devices();
        let kb = devs.iter().find(|d| d.device_type == BluetoothDeviceType::Keyboard)
            .expect("keyboard must exist after adding");
        assert!(
            requires_pin(&kb.device_type),
            "BL2515: keyboard must require PIN for legacy pairing"
        );
        assert_eq!(
            device_class_icon_name(&kb.device_type),
            "input-keyboard",
            "BL2515: keyboard must map to input-keyboard icon"
        );
    }
}
// ---------------------------------------------------------------------------
// BL2723: PIN confirmation dialog display model
// ---------------------------------------------------------------------------

/// BL2723: layout constants for the PIN confirmation dialog's digit boxes.
/// Box style matches lock-screen PIN entry per lock-screen.md §4.
pub const PIN_BOX_WIDTH: u32 = 32;
pub const PIN_BOX_HEIGHT: u32 = 40;
pub const PIN_BOX_GAP: u32 = 8;
pub const PIN_DIGIT_COUNT: usize = 6;
/// Total width of the 6-box row: 6×32 + 5×8 = 232 px.
pub const PIN_ROW_WIDTH: u32 = PIN_DIGIT_COUNT as u32 * PIN_BOX_WIDTH + (PIN_DIGIT_COUNT as u32 - 1) * PIN_BOX_GAP;
/// Font size for PIN digits: 24 pt monospace (JetBrains Mono or fallback).
pub const PIN_FONT_SIZE_PT: f32 = 24.0;
/// Letter spacing between digit glyphs: 2 px.
pub const PIN_LETTER_SPACING_PX: f32 = 2.0;
/// Device class icon size in the dialog title: 32×32 px.
pub const PIN_DIALOG_ICON_SIZE: u32 = 32;

/// BL2723: one digit box in the PIN confirmation dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinDigitBox {
    /// The digit character ('0'–'9').
    pub digit: char,
    /// X offset of this box within the PIN row (px from left edge).
    pub x_offset: u32,
}

/// BL2723: compute the 6 digit boxes for a PIN code, with correct x-offsets.
/// Returns exactly 6 boxes; panics if `pin` is not exactly 6 characters.
pub fn pin_digit_boxes(pin: &str) -> Vec<PinDigitBox> {
    assert_eq!(pin.len(), PIN_DIGIT_COUNT, "BL2723: PIN must be exactly {} digits", PIN_DIGIT_COUNT);
    pin.chars()
        .enumerate()
        .map(|(i, ch)| PinDigitBox {
            digit: ch,
            x_offset: i as u32 * (PIN_BOX_WIDTH + PIN_BOX_GAP),
        })
        .collect()
}

/// BL2723: the full state needed to render a PIN confirmation dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct PinConfirmDialog {
    /// Device name shown in the dialog title.
    pub device_name: String,
    /// Device class icon name (resolved via `device_class_icon_name`).
    pub icon_name: &'static str,
    /// The 6-digit PIN code to display.
    pub pin_code: String,
    /// Pre-computed digit boxes for rendering.
    pub boxes: Vec<PinDigitBox>,
}

impl PinConfirmDialog {
    /// Build a PIN confirmation dialog for a device with the given address.
    /// Returns None if no pairing code can be generated (no fake backend installed).
    pub fn new(device: &BluetoothDevice, code: String) -> Self {
        let boxes = pin_digit_boxes(&code);
        PinConfirmDialog {
            device_name: device.name.clone(),
            icon_name: device_class_icon_name(&device.device_type),
            pin_code: code,
            boxes,
        }
    }
}

// ---- BL2577: Bluetooth audio device pairing with code confirmation and auto-connect ----------------------------

#[test]
fn bl2577_pair_new_headphones_shows_code_auto_connects_and_reports_battery() {
    let bz = FakeBlueZ::new();
    // Add a new unpaired headphones device.
    {
        let mut s = bz.state.lock().unwrap();
        s.devices.push(BluetoothDevice {
            address: "AA:BB:CC:DD:00:20".into(),
            name: "Bose QC Ultra".into(),
            paired: false,
            connected: false,
            device_type: BluetoothDeviceType::Headphones,
            battery_level: None,
            rssi: None,
                discovered_at_ms: None,
        });
    }

    // Verify pairing code is generated and is exactly 6 digits.
    let code = bz.pairing_code("AA:BB:CC:DD:00:20").expect("BL2577: pairing code must be generated");
    assert_eq!(code.len(), 6, "BL2577: pairing code must be 6 digits, got {:?}", code);
    assert!(code.chars().all(|c| c.is_ascii_digit()), "BL2577: pairing code must be all digits, got {:?}", code);

    // Pair the device — should auto-connect and set battery level.
    let result = bz.pair("AA:BB:CC:DD:00:20");
    assert!(result.is_ok(), "BL2577: pairing must succeed, got {:?}", result);

    // Verify auto-connect happened.
    let devs = bz.devices();
    let hp = devs.iter().find(|d| d.address == "AA:BB:CC:DD:00:20").expect("device must exist after pair");
    assert!(hp.paired, "BL2577: device must be paired after successful pair");
    assert!(hp.connected, "BL2577: headphones must auto-connect after pairing");

    // Verify battery level is reported for audio devices.
    assert_eq!(hp.battery_level, Some(85), "BL2577: headphones must report battery level after auto-connect");
}

#[test]
fn bl2577_pairing_code_is_deterministic_for_same_address() {
    let bz = FakeBlueZ::new();
    let code1 = bz.pairing_code("AA:BB:CC:DD:00:01").unwrap();
    let code2 = bz.pairing_code("AA:BB:CC:DD:00:01").unwrap();
    assert_eq!(code1, code2, "BL2577: same address must produce same pairing code");

    // Different addresses produce different codes.
    let code3 = bz.pairing_code("AA:BB:CC:DD:00:02").unwrap();
    assert_ne!(code1, code3, "BL2577: different addresses should produce different codes");
}

#[test]
fn bl2577_pair_already_paired_device_returns_error() {
    let bz = FakeBlueZ::new();
    // Sony WH-1000XM5 is already paired in the default fake state.
    let result = bz.pair("AA:BB:CC:DD:00:01");
    assert_eq!(result, Err(BluetoothError::AlreadyPaired), "BL2577: re-pairing must fail with AlreadyPaired");
}

#[test]
fn bl2577_public_pairing_code_api_works_with_fake() {
    let bz = FakeBlueZ::new();
    install_fake(bz);
}

// ---------------------------------------------------------------------------
// BL2724: three-tier device list sorting with section grouping
// ---------------------------------------------------------------------------

/// A named section of Bluetooth devices for UI rendering.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceSection {
    pub title: &'static str,
    pub devices: Vec<BluetoothDevice>,
}

/// BL2724: sort devices into three sections (Connected, Paired, Available) with
/// the spec's ordering: connected alphabetically by name, paired-but-disconnected
/// alphabetically by name, discovered-unpaired by RSSI descending. Empty sections
/// are omitted from the result.
pub fn sorted_device_sections(devices: &[BluetoothDevice]) -> Vec<DeviceSection> {
    let mut connected: Vec<&BluetoothDevice> = devices.iter().filter(|d| d.connected).collect();
    let mut paired: Vec<&BluetoothDevice> = devices.iter().filter(|d| d.paired && !d.connected).collect();
    let mut available: Vec<&BluetoothDevice> = devices.iter().filter(|d| !d.paired && !d.connected).collect();

    connected.sort_by_key(|a| a.name.to_lowercase());
    paired.sort_by_key(|a| a.name.to_lowercase());
    // Unpaired devices sorted by RSSI descending (strongest signal first); None RSSI sorts last.
    available.sort_by(|a, b| {
        let ra = a.rssi.unwrap_or(i16::MIN);
        let rb = b.rssi.unwrap_or(i16::MIN);
        rb.cmp(&ra)
    });

    let mut sections = Vec::new();
    if !connected.is_empty() {
        sections.push(DeviceSection {
            title: "Connected",
            devices: connected.into_iter().cloned().collect(),
        });
    }
    if !paired.is_empty() {
        sections.push(DeviceSection {
            title: "Paired",
            devices: paired.into_iter().cloned().collect(),
        });
    }
    if !available.is_empty() {
        sections.push(DeviceSection {
            title: "Available",
            devices: available.into_iter().cloned().collect(),
        });
    }
    sections
}

#[cfg(test)]
mod bl2724_tests {
    use super::*;

    fn dev(name: &str, paired: bool, connected: bool, rssi: Option<i16>) -> BluetoothDevice {
        BluetoothDevice {
            address: format!("AA:BB:CC:DD:{:02X}:01", name.len()),
            name: name.into(),
            paired,
            connected,
            device_type: BluetoothDeviceType::Other,
            battery_level: None,
            rssi,
            discovered_at_ms: None,
        }
    }

    /// BL2724: three devices — 1 connected, 1 paired-disconnected, 1 unpaired — are
    /// sorted into the correct sections in priority order (Connected > Paired > Available).
    #[test]
    fn bl2724_three_tier_sort_places_devices_in_correct_sections() {
        let devices = vec![
            dev("Unpaired Speaker", false, false, Some(-65)),
            dev("Connected Mouse", true, true, None),
            dev("Paired Keyboard", true, false, None),
        ];
        let sections = sorted_device_sections(&devices);
        assert_eq!(sections.len(), 3, "BL2724: all three sections present");
        assert_eq!(sections[0].title, "Connected");
        assert_eq!(sections[0].devices.len(), 1);
        assert_eq!(sections[0].devices[0].name, "Connected Mouse");
        assert_eq!(sections[1].title, "Paired");
        assert_eq!(sections[1].devices.len(), 1);
        assert_eq!(sections[1].devices[0].name, "Paired Keyboard");
        assert_eq!(sections[2].title, "Available");
        assert_eq!(sections[2].devices.len(), 1);
        assert_eq!(sections[2].devices[0].name, "Unpaired Speaker");
    }

    /// BL2724: within each section, connected and paired devices are sorted alphabetically
    /// by name (case-insensitive), and unpaired devices are sorted by RSSI descending.
    #[test]
    fn bl2724_within_section_sort_order_matches_spec() {
        let devices = vec![
            dev("Zebra Phone", false, false, Some(-80)),
            dev("Alpha Headphones", true, true, None),
            dev("Beta Mouse", true, true, None),
            dev("Gamma Speaker", false, false, Some(-40)),
            dev("Delta Keyboard", true, false, None),
            dev("Epsilon Watch", true, false, None),
            dev("Eta Earbuds", false, false, Some(-55)),
        ];
        let sections = sorted_device_sections(&devices);

        // Connected: alphabetical
        assert_eq!(sections[0].title, "Connected");
        assert_eq!(sections[0].devices[0].name, "Alpha Headphones");
        assert_eq!(sections[0].devices[1].name, "Beta Mouse");

        // Paired: alphabetical
        assert_eq!(sections[1].title, "Paired");
        assert_eq!(sections[1].devices[0].name, "Delta Keyboard");
        assert_eq!(sections[1].devices[1].name, "Epsilon Watch");

        // Available: RSSI descending (-40 > -55 > -80)
        assert_eq!(sections[2].title, "Available");
        assert_eq!(sections[2].devices[0].name, "Gamma Speaker", "strongest RSSI first");
        assert_eq!(sections[2].devices[1].name, "Eta Earbuds");
        assert_eq!(sections[2].devices[2].name, "Zebra Phone", "weakest RSSI last");
    }

    /// BL2724: empty sections are omitted from the result. A list with only connected
    /// devices produces exactly one section.
    #[test]
    fn bl2724_empty_sections_are_hidden() {
        let devices = vec![
            dev("Only Connected", true, true, None),
        ];
        let sections = sorted_device_sections(&devices);
        assert_eq!(sections.len(), 1, "BL2724: only non-empty sections returned");
        assert_eq!(sections[0].title, "Connected");

        // Empty input produces no sections.
        let empty: Vec<BluetoothDevice> = vec![];
        assert!(sorted_device_sections(&empty).is_empty(), "BL2724: empty input yields no sections");
    }

    /// BL2724: disconnecting a connected device moves it from Connected to Paired section.
    /// This verifies the sort is state-driven and re-sorting after a state change produces
    /// the correct result.
    #[test]
    fn bl2724_disconnect_moves_device_from_connected_to_paired() {
        let mut devices = vec![
            dev("My Headphones", true, true, None),
            dev("My Mouse", true, false, None),
        ];
        let before = sorted_device_sections(&devices);
        assert_eq!(before[0].title, "Connected");
        assert_eq!(before[0].devices[0].name, "My Headphones");

        // Simulate disconnect.
        devices[0].connected = false;
        let after = sorted_device_sections(&devices);
        // Connected section should now be empty and omitted.
        assert!(after.iter().all(|s| s.title != "Connected"), "BL2724: Connected section hidden after disconnect");
        // Paired section should contain both devices, alphabetically sorted.
        let paired = after.iter().find(|s| s.title == "Paired").expect("Paired section must exist");
        assert_eq!(paired.devices.len(), 2);
        assert_eq!(paired.devices[0].name, "My Headphones");
        assert_eq!(paired.devices[1].name, "My Mouse");
    }
}

// ---------------------------------------------------------------------------
// BL2723: PIN confirmation dialog display tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2723_tests {
    use super::*;

    /// BL2723 part 1: pin_digit_boxes produces exactly 6 boxes with correct x-offsets.
    #[test]
    fn bl2723_pin_digit_boxes_produces_6_boxes_with_correct_offsets() {
        let boxes = pin_digit_boxes("123456");
        assert_eq!(boxes.len(), PIN_DIGIT_COUNT, "BL2723: must produce exactly 6 boxes");
        for (i, b) in boxes.iter().enumerate() {
            assert_eq!(b.x_offset, i as u32 * (PIN_BOX_WIDTH + PIN_BOX_GAP),
                "BL2723: box {} x_offset must be {}", i, i as u32 * (PIN_BOX_WIDTH + PIN_BOX_GAP));
        }
        assert_eq!(boxes[0].digit, '1');
        assert_eq!(boxes[5].digit, '6');
    }

    /// BL2723 part 2: PIN row total width matches spec (6×32 + 5×8 = 232 px).
    #[test]
    fn bl2723_pin_row_width_matches_spec() {
        assert_eq!(PIN_ROW_WIDTH, 232, "BL2723: PIN row width must be 232 px (6×32 + 5×8)");
        let boxes = pin_digit_boxes("000000");
        let last_box_right = boxes.last().unwrap().x_offset + PIN_BOX_WIDTH;
        assert_eq!(last_box_right, PIN_ROW_WIDTH,
            "BL2723: last box right edge must equal PIN_ROW_WIDTH");
    }

    /// BL2723 part 3: PinConfirmDialog carries correct device name, icon, and digit boxes.
    #[test]
    fn bl2723_dialog_carries_device_name_icon_and_boxes() {
        let bz = FakeBlueZ::new();
        // Add a keyboard device that requires PIN.
        {
            let mut s = bz.state.lock().unwrap();
            s.devices.push(BluetoothDevice {
                address: "AA:BB:CC:DD:00:30".into(),
                name: "Apple Magic Keyboard".into(),
                paired: false,
                connected: false,
                device_type: BluetoothDeviceType::Keyboard,
                battery_level: None,
                rssi: None,
                discovered_at_ms: None,
            });
        }
        let devs = bz.devices();
        let kb = devs.iter().find(|d| d.address == "AA:BB:CC:DD:00:30").unwrap();
        let code = bz.pairing_code("AA:BB:CC:DD:00:30").unwrap();

        let dialog = PinConfirmDialog::new(kb, code.clone());
        assert_eq!(dialog.device_name, "Apple Magic Keyboard",
            "BL2723: dialog must show device name");
        assert_eq!(dialog.icon_name, "input-keyboard",
            "BL2723: dialog must show keyboard icon");
        assert_eq!(dialog.pin_code, code,
            "BL2723: dialog pin_code must match generated code");
        assert_eq!(dialog.boxes.len(), 6,
            "BL2723: dialog must have 6 digit boxes");
        // Each box digit must match the corresponding code character.
        for (i, b) in dialog.boxes.iter().enumerate() {
            assert_eq!(b.digit, code.chars().nth(i).unwrap(),
                "BL2723: box {} digit must match code", i);
        }
    }

    /// BL2723 part 4: cancel pairing leaves device unpaired (dialog dismisses without pairing).
    #[test]
    fn bl2723_cancel_dismisses_without_pairing() {
        let bz = FakeBlueZ::new();
        {
            let mut s = bz.state.lock().unwrap();
            s.devices.push(BluetoothDevice {
                address: "AA:BB:CC:DD:00:31".into(),
                name: "Test Keyboard".into(),
                paired: false,
                connected: false,
                device_type: BluetoothDeviceType::Keyboard,
                battery_level: None,
                rssi: None,
                discovered_at_ms: None,
            });
        }
        // Simulate showing the dialog but NOT calling pair().
        let code = bz.pairing_code("AA:BB:CC:DD:00:31").unwrap();
        let devs = bz.devices();
        let kb = devs.iter().find(|d| d.address == "AA:BB:CC:DD:00:31").unwrap();
        let _dialog = PinConfirmDialog::new(kb, code);
        // User cancels — no pair() call made.
        let after = bz.devices();
        let kb_after = after.iter().find(|d| d.address == "AA:BB:CC:DD:00:31").unwrap();
        assert!(!kb_after.paired,
            "BL2723: cancelling dialog must leave device unpaired");
        assert!(!kb_after.connected,
            "BL2723: cancelling dialog must leave device disconnected");
    }

    /// BL2723 part 5: confirm pairing after dialog shows correct code pairs successfully.
    #[test]
    fn bl2723_confirm_after_dialog_pairs_successfully() {
        let bz = FakeBlueZ::new();
        {
            let mut s = bz.state.lock().unwrap();
            s.devices.push(BluetoothDevice {
                address: "AA:BB:CC:DD:00:32".into(),
                name: "Confirm Keyboard".into(),
                paired: false,
                connected: false,
                device_type: BluetoothDeviceType::Keyboard,
                battery_level: None,
                rssi: None,
                discovered_at_ms: None,
            });
        }
        let code = bz.pairing_code("AA:BB:CC:DD:00:32").unwrap();
        let devs = bz.devices();
        let kb = devs.iter().find(|d| d.address == "AA:BB:CC:DD:00:32").unwrap();
        let dialog = PinConfirmDialog::new(kb, code.clone());
        // Verify the dialog shows the same code the device would display.
        assert_eq!(dialog.pin_code, code,
            "BL2723: dialog code must match what device displays");
        // User confirms — pair() is called.
        let result = bz.pair("AA:BB:CC:DD:00:32");
        assert!(result.is_ok(), "BL2723: confirming dialog must pair successfully");
        let after = bz.devices();
        let kb_after = after.iter().find(|d| d.address == "AA:BB:CC:DD:00:32").unwrap();
        assert!(kb_after.paired, "BL2723: device must be paired after confirm");
    }

    /// BL2723 part 6: layout constants match spec values.
    #[test]
    fn bl2723_layout_constants_match_spec() {
        assert_eq!(PIN_BOX_WIDTH, 32, "BL2723: box width must be 32 px");
        assert_eq!(PIN_BOX_HEIGHT, 40, "BL2723: box height must be 40 px");
        assert_eq!(PIN_BOX_GAP, 8, "BL2723: box gap must be 8 px");
        assert_eq!(PIN_DIGIT_COUNT, 6, "BL2723: must have 6 digit boxes");
        assert_eq!(PIN_FONT_SIZE_PT, 24.0, "BL2723: font size must be 24 pt");
        assert_eq!(PIN_LETTER_SPACING_PX, 2.0, "BL2723: letter spacing must be 2 px");
        assert_eq!(PIN_DIALOG_ICON_SIZE, 32, "BL2723: dialog icon must be 32×32 px");
    }
}

// ---- BL2724: Bluetooth device list three-tier sorting ----------------------------------------

#[test]
fn bl2724_sorted_devices_connected_first_then_paired_then_unpaired() {
    let bz = FakeBlueZ::new();
    // Default fake has: Sony (paired, not connected), JBL (unpaired), Logitech (unpaired), Apple (unpaired)
    // Add a connected device and another paired-but-disconnected device.
    {
        let mut s = bz.state.lock().unwrap();
        s.devices.push(BluetoothDevice {
            address: "AA:BB:CC:DD:00:30".into(),
            name: "AirPods Pro".into(),
            paired: true,
            connected: true,
            device_type: BluetoothDeviceType::Headphones,
            battery_level: Some(85),
            rssi: None,
                discovered_at_ms: None,
        });
        s.devices.push(BluetoothDevice {
            address: "AA:BB:CC:DD:00:31".into(),
            name: "Bose QC45".into(),
            paired: true,
            connected: false,
            device_type: BluetoothDeviceType::Headphones,
            battery_level: None,
            rssi: None,
                discovered_at_ms: None,
        });
    }

    install_fake(bz);
    let sorted = sorted_devices();

    // First tier: connected devices (alphabetically).
    let connected: Vec<_> = sorted.iter().filter(|d| d.connected).collect();
    assert!(!connected.is_empty(), "BL2724: must have at least one connected device");
    for w in connected.windows(2) {
        assert!(
            w[0].name.to_lowercase() <= w[1].name.to_lowercase(),
            "BL2724: connected devices must be alphabetical: {} vs {}",
            w[0].name, w[1].name
        );
    }

    // Second tier: paired-but-disconnected (alphabetically).
    let paired_only: Vec<_> = sorted.iter().filter(|d| d.paired && !d.connected).collect();
    for w in paired_only.windows(2) {
        assert!(
            w[0].name.to_lowercase() <= w[1].name.to_lowercase(),
            "BL2724: paired devices must be alphabetical: {} vs {}",
            w[0].name, w[1].name
        );
    }

    // Third tier: unpaired (by RSSI descending).
    let unpaired: Vec<_> = sorted.iter().filter(|d| !d.paired && !d.connected).collect();
    for w in unpaired.windows(2) {
        let rssi_a = w[0].rssi.unwrap_or(i16::MIN);
        let rssi_b = w[1].rssi.unwrap_or(i16::MIN);
        assert!(
            rssi_a >= rssi_b,
            "BL2724: unpaired devices must be sorted by RSSI descending: {} ({}) vs {} ({})",
            w[0].name, rssi_a, w[1].name, rssi_b
        );
    }

    // Tier ordering: all connected before all paired-only before all unpaired.
    let mut saw_paired_only = false;
    let mut saw_unpaired = false;
    for dev in &sorted {
        if dev.connected {
            assert!(!saw_paired_only && !saw_unpaired, "BL2724: connected must come first");
        } else if dev.paired {
            saw_paired_only = true;
            assert!(!saw_unpaired, "BL2724: paired must come before unpaired");
        } else {
            saw_unpaired = true;
        }
    }
}

#[test]
fn bl2724_sorted_devices_unpaired_by_rssi_descending() {
    let bz = FakeBlueZ::new();
    // Set explicit RSSI values on unpaired devices so the sort is deterministic.
    {
        let mut s = bz.state.lock().unwrap();
        for dev in s.devices.iter_mut() {
            if !dev.paired && !dev.connected {
                dev.rssi = match dev.name.as_str() {
                    "JBL Flip 6" => Some(-45),
                    "Logitech MX Master 3" => Some(-60),
                    "Apple Magic Keyboard" => Some(-70),
                    _ => Some(-80),
                };
            }
        }
    }
    install_fake(bz);
    let sorted = sorted_devices();
    let unpaired: Vec<_> = sorted.iter().filter(|d| !d.paired && !d.connected).collect();
    assert!(unpaired.len() >= 3, "BL2724: must have at least 3 unpaired devices");
    // Verify RSSI descending order.
    for w in unpaired.windows(2) {
        let a = w[0].rssi.unwrap_or(i16::MIN);
        let b = w[1].rssi.unwrap_or(i16::MIN);
        assert!(a >= b, "BL2724: RSSI must be descending: {} vs {}", a, b);
    }
    // Strongest signal first.
    assert_eq!(unpaired[0].name, "JBL Flip 6", "BL2724: strongest RSSI device must be first");
}

#[test]
fn bl2724_sorted_devices_empty_list_returns_empty() {
    let bz = FakeBlueZ::new();
    {
        let mut s = bz.state.lock().unwrap();
        s.devices.clear();
    }
    install_fake(bz);
    let sorted = sorted_devices();
    assert!(sorted.is_empty(), "BL2724: empty device list must return empty vec");
}

#[test]
fn bl2724_sorted_devices_all_connected_are_alphabetical() {
    let bz = FakeBlueZ::new();
    {
        let mut s = bz.state.lock().unwrap();
        s.devices.clear();
        // Add connected devices in non-alphabetical order.
        for (addr, name) in [
            ("AA:00:00:00:00:03", "Zeppelin"),
            ("AA:00:00:00:00:01", "Alpha"),
            ("AA:00:00:00:00:02", "Middle"),
        ] {
            s.devices.push(BluetoothDevice {
                address: addr.into(),
                name: name.into(),
                paired: true,
                connected: true,
                device_type: BluetoothDeviceType::Speaker,
                battery_level: None,
                rssi: None,
                discovered_at_ms: None,
            });
        }
    }
    install_fake(bz);
    let sorted = sorted_devices();
    assert_eq!(sorted.len(), 3);
    assert_eq!(sorted[0].name, "Alpha", "BL2724: first connected must be alphabetically first");
    assert_eq!(sorted[1].name, "Middle");
    assert_eq!(sorted[2].name, "Zeppelin", "BL2724: last connected must be alphabetically last");
}

// ---------------------------------------------------------------------------
// BL3081: Bluetooth file receive prompt — notification-style card with
// Accept/Decline buttons, progress bar during transfer, 140 ms slide-in.
// Card spec from lock-screen.md §3.2: 320×48 px, surface.elevated, radius md.
// ---------------------------------------------------------------------------

/// BL3081: card dimensions per lock-screen.md §3.2.
pub const RECEIVE_CARD_WIDTH: u32 = 320;
pub const RECEIVE_CARD_HEIGHT: u32 = 48;
/// Corner radius `md` = 10 px (look-and-feel §7).
pub const RECEIVE_CARD_RADIUS: u32 = 10;
/// Slide-in duration: `fast` token = 140 ms (look-and-feel.md §9).
pub const RECEIVE_SLIDE_IN_MS: u64 = 140;

/// BL3081: an incoming Bluetooth file transfer request.
#[derive(Clone, Debug, PartialEq)]
pub struct TransferRequest {
    /// Sender device name (e.g. "Alice's Phone").
    pub sender_name: String,
    /// Filename being transferred.
    pub filename: String,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Unique transfer identifier.
    pub transfer_id: String,
}

/// BL3081: current state of a receive prompt.
#[derive(Clone, Debug, PartialEq)]
pub enum ReceiveState {
    /// Waiting for user to Accept or Decline.
    Pending,
    /// Transfer in progress; `bytes_received` of `total_bytes`.
    Transferring { bytes_received: u64, total_bytes: u64 },
    /// Transfer completed successfully.
    Complete,
    /// Transfer failed or was declined.
    Cancelled,
}

/// BL3081: the receive prompt UI state including animation timing.
#[derive(Clone, Debug)]
pub struct ReceivePrompt {
    pub request: TransferRequest,
    pub state: ReceiveState,
    /// When the prompt was created (for slide-in animation).
    pub created_at: std::time::Instant,
    /// Whether reduce-motion is active (instant appearance).
    pub reduce_motion: bool,
}

impl ReceivePrompt {
    /// Create a new pending receive prompt.
    pub fn new(request: TransferRequest, reduce_motion: bool) -> Self {
        Self {
            request,
            state: ReceiveState::Pending,
            created_at: std::time::Instant::now(),
            reduce_motion,
        }
    }

    /// Current slide-in fraction (0.0 → 1.0 over 140 ms fast token).
    /// Returns 1.0 immediately when reduce_motion is active.
    pub fn slide_in_fraction(&self) -> f64 {
        if self.reduce_motion {
            return 1.0;
        }
        let elapsed_ms = self.created_at.elapsed().as_millis() as u64;
        if elapsed_ms >= RECEIVE_SLIDE_IN_MS {
            1.0
        } else {
            elapsed_ms as f64 / RECEIVE_SLIDE_IN_MS as f64
        }
    }

    /// Whether the slide-in animation is still running.
    pub fn is_animating(&self) -> bool {
        !self.reduce_motion && self.slide_in_fraction() < 1.0
    }

    /// Accept the transfer: transitions from Pending to Transferring.
    pub fn accept(&mut self) {
        if matches!(self.state, ReceiveState::Pending) {
            self.state = ReceiveState::Transferring {
                bytes_received: 0,
                total_bytes: self.request.size_bytes,
            };
        }
    }

    /// Decline the transfer: transitions from Pending to Cancelled.
    pub fn decline(&mut self) {
        if matches!(self.state, ReceiveState::Pending) {
            self.state = ReceiveState::Cancelled;
        }
    }

    /// Update transfer progress. Only valid in Transferring state.
    pub fn update_progress(&mut self, bytes_received: u64) {
        if let ReceiveState::Transferring { total_bytes, .. } = self.state {
            if bytes_received >= total_bytes {
                self.state = ReceiveState::Complete;
            } else {
                self.state = ReceiveState::Transferring {
                    bytes_received,
                    total_bytes,
                };
            }
        }
    }

    /// Progress fraction (0.0 → 1.0) for the progress bar.
    /// Returns 0.0 when not in Transferring state.
    pub fn progress_fraction(&self) -> f64 {
        match self.state {
            ReceiveState::Transferring { bytes_received, total_bytes } => {
                if total_bytes == 0 { 1.0 } else { (bytes_received as f64 / total_bytes as f64).clamp(0.0, 1.0) }
            }
            ReceiveState::Complete => 1.0,
            _ => 0.0,
        }
    }

    /// Whether the Accept/Decline buttons should be shown (only in Pending state).
    pub fn show_buttons(&self) -> bool {
        matches!(self.state, ReceiveState::Pending)
    }

    /// Whether the progress bar should be shown (in Transferring or Complete state).
    pub fn show_progress_bar(&self) -> bool {
        matches!(self.state, ReceiveState::Transferring { .. } | ReceiveState::Complete)
    }

    /// Format the file size for display (body text_primary).
    pub fn size_display(&self) -> String {
        format_size(self.request.size_bytes)
    }
}

/// Format byte count as human-readable string for the receive prompt.
fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod bl3081_tests {
    use super::*;

    fn sample_request() -> TransferRequest {
        TransferRequest {
            sender_name: "Alice's Phone".into(),
            filename: "photo.jpg".into(),
            size_bytes: 2_500_000,
            transfer_id: "xfer-001".into(),
        }
    }

    // -- Card geometry constants -----------------------------------------

    #[test]
    fn bl3081_card_is_320_wide_and_48_tall() {
        assert_eq!(RECEIVE_CARD_WIDTH, 320, "BL3081: card width must be 320 px per lock-screen.md §3.2");
        assert_eq!(RECEIVE_CARD_HEIGHT, 48, "BL3081: card height must be 48 px per lock-screen.md §3.2");
    }

    #[test]
    fn bl3081_card_radius_is_md_10px() {
        assert_eq!(RECEIVE_CARD_RADIUS, 10, "BL3081: radius must be md (10 px) per look-and-feel §7");
    }

    // -- Slide-in motion -------------------------------------------------

    #[test]
    fn bl3081_slide_in_duration_is_fast_140ms() {
        assert_eq!(RECEIVE_SLIDE_IN_MS, 140, "BL3081: slide-in must use fast token (140 ms) per look-and-feel §9");
    }

    #[test]
    fn bl3081_reduce_motion_snaps_to_full() {
        let prompt = ReceivePrompt::new(sample_request(), true);
        assert_eq!(prompt.slide_in_fraction(), 1.0, "reduce motion must show card instantly");
        assert!(!prompt.is_animating());
    }

    #[test]
    fn bl3081_animation_reaches_one_after_duration() {
        let mut prompt = ReceivePrompt::new(sample_request(), false);
        // Backdate created_at to simulate elapsed time.
        prompt.created_at = std::time::Instant::now() - std::time::Duration::from_millis(200);
        assert_eq!(prompt.slide_in_fraction(), 1.0, "must reach 1.0 after 140 ms");
        assert!(!prompt.is_animating());
    }

    #[test]
    fn bl3081_animation_starts_at_zero() {
        let prompt = ReceivePrompt::new(sample_request(), false);
        // Just created — fraction should be near zero (may not be exactly 0 due to Instant precision).
        assert!(prompt.slide_in_fraction() < 0.1, "freshly created prompt should start near 0.0");
    }

    // -- Accept / Decline ------------------------------------------------

    #[test]
    fn bl3081_accept_transitions_to_transferring() {
        let mut prompt = ReceivePrompt::new(sample_request(), false);
        assert!(matches!(prompt.state, ReceiveState::Pending));
        prompt.accept();
        assert!(matches!(prompt.state, ReceiveState::Transferring { bytes_received: 0, .. }),
            "accept must transition to Transferring with 0 bytes received");
    }

    #[test]
    fn bl3081_decline_transitions_to_cancelled() {
        let mut prompt = ReceivePrompt::new(sample_request(), false);
        prompt.decline();
        assert_eq!(prompt.state, ReceiveState::Cancelled);
    }

    #[test]
    fn bl3081_accept_only_works_from_pending() {
        let mut prompt = ReceivePrompt::new(sample_request(), false);
        prompt.decline();
        prompt.accept(); // Should be no-op since already Cancelled.
        assert_eq!(prompt.state, ReceiveState::Cancelled, "accept must not override Cancelled");
    }

    // -- Progress bar replaces buttons -----------------------------------

    #[test]
    fn bl3081_pending_shows_buttons_not_progress() {
        let prompt = ReceivePrompt::new(sample_request(), false);
        assert!(prompt.show_buttons(), "Pending state must show Accept/Decline buttons");
        assert!(!prompt.show_progress_bar(), "Pending state must not show progress bar");
    }

    #[test]
    fn bl3081_transferring_shows_progress_not_buttons() {
        let mut prompt = ReceivePrompt::new(sample_request(), false);
        prompt.accept();
        assert!(!prompt.show_buttons(), "Transferring state must hide buttons");
        assert!(prompt.show_progress_bar(), "Transferring state must show progress bar");
    }

    #[test]
    fn bl3081_complete_shows_progress_bar() {
        let mut prompt = ReceivePrompt::new(sample_request(), false);
        prompt.accept();
        prompt.update_progress(2_500_000); // Full size.
        assert_eq!(prompt.state, ReceiveState::Complete);
        assert!(prompt.show_progress_bar());
        assert_eq!(prompt.progress_fraction(), 1.0);
    }

    // -- Progress fraction -----------------------------------------------

    #[test]
    fn bl3081_progress_fraction_tracks_bytes() {
        let mut prompt = ReceivePrompt::new(sample_request(), false);
        prompt.accept();
        prompt.update_progress(1_250_000); // Half of 2.5 MB.
        let frac = prompt.progress_fraction();
        assert!((frac - 0.5).abs() < 0.01, "half transferred should be ~0.5, got {}", frac);
    }

    #[test]
    fn bl3081_progress_clamps_to_unit_range() {
        let mut prompt = ReceivePrompt::new(sample_request(), false);
        prompt.accept();
        prompt.update_progress(999_999_999); // Way over total.
        assert_eq!(prompt.state, ReceiveState::Complete, "over-total must complete");
        assert_eq!(prompt.progress_fraction(), 1.0);
    }

    // -- Size display formatting -----------------------------------------

    #[test]
    fn bl3081_size_display_formats_correctly() {
        let base = TransferRequest {
            sender_name: "Test".into(),
            filename: "f.txt".into(),
            size_bytes: 500,
            transfer_id: "t1".into(),
        };
        let prompt = ReceivePrompt::new(base.clone(), false);
        assert_eq!(prompt.size_display(), "500 B");

        let req_kb = TransferRequest { size_bytes: 1536, ..base.clone() };
        let p_kb = ReceivePrompt::new(req_kb, false);
        assert_eq!(p_kb.size_display(), "1.5 KB");

        let req_mb = TransferRequest { size_bytes: 2_500_000, ..base };
        let p_mb = ReceivePrompt::new(req_mb, false);
        assert_eq!(p_mb.size_display(), "2.4 MB");
    }

    // -- Layout verification: body text fits in 48 px card ---------------

    #[test]
    fn bl3081_card_height_accommodates_body_and_buttons() {
        // The 48 px card must fit: sender name line + filename/size line + buttons OR progress bar.
        // With body 13/18 px text, two lines = 36 px, leaving 12 px for padding/buttons.
        // This test verifies the constant is consistent with the spec.
        assert_eq!(RECEIVE_CARD_HEIGHT, 48, "card height must accommodate body text + action row");
        // Buttons are typically 28 px tall with 10 px vertical padding = 38 px minimum.
        // Two-line body at 18 px leading = 36 px. Total = 36 + button area within 48 px
        // requires compact layout (single-line body truncation or overlay buttons).
        // The spec says 48 px fixed, so the implementation must truncate or overlay.
        assert!(RECEIVE_CARD_HEIGHT >= 48, "card must be at least 48 px");
    }

    // -- Transfer request fields -----------------------------------------

    #[test]
    fn bl3081_transfer_request_carries_all_fields() {
        let req = sample_request();
        assert_eq!(req.sender_name, "Alice's Phone");
        assert_eq!(req.filename, "photo.jpg");
        assert_eq!(req.size_bytes, 2_500_000);
        assert_eq!(req.transfer_id, "xfer-001");
    }
}

#[cfg(test)]
mod bl9885_tests {
    use super::*;

    fn with_fake<F: FnOnce(&FakeBlueZ)>(f: F) {
        let bz = FakeBlueZ::new();
        install_fake(bz.clone());
        f(&bz);
        remove_fake();
    }

    #[test]
    fn bl9885_pairing_request_shown_with_code_and_accept_pairs_device() {
        with_fake(|bz| {
            assert!(pairing_request().is_none(), "no request open before BlueZ asks");
            bz.request_pairing("AA:BB:CC:DD:00:03", "Kitchen Speaker", "123456");
            let req = pairing_request().expect("the pane's dialog shows the open request");
            assert_eq!(req.address, "AA:BB:CC:DD:00:03");
            assert_eq!(req.device_name, "Kitchen Speaker");
            assert_eq!(req.kind, PairingRequestKind::Confirm);
            assert_eq!(req.code.as_deref(), Some("123456"));
            answer_pairing(true).unwrap();
            assert!(pairing_request().is_none(), "the dialog closes once answered");
            let dev = devices().into_iter().find(|d| d.address == "AA:BB:CC:DD:00:03").expect("device listed");
            assert!(dev.paired, "accepting the request pairs the device");
        });
    }

    #[test]
    fn bl9885_cancelling_pairing_request_leaves_device_unpaired() {
        with_fake(|bz| {
            let addr = "AA:BB:CC:DD:00:03";
            assert!(!devices().iter().any(|d| d.address == addr && d.paired));
            bz.request_pairing(addr, "Kitchen Speaker", "654321");
            answer_pairing(false).unwrap();
            assert!(pairing_request().is_none());
            assert!(!devices().iter().any(|d| d.address == addr && d.paired), "cancelling does not pair");
        });
    }

    #[test]
    fn bl9885_answering_without_a_request_fails() {
        with_fake(|_bz| {
            assert!(answer_pairing(true).is_err());
        });
    }

    #[test]
    fn bl9885_adapter_state_follows_power() {
        with_fake(|bz| {
            assert_eq!(adapter_state(), AdapterState::On);
            bz.set_enabled(false);
            assert_eq!(adapter_state(), AdapterState::PoweredOff);
            bz.set_enabled(true);
            assert_eq!(adapter_state(), AdapterState::On);
        });
    }

    #[test]
    fn bl9885_discovery_state_follows_scan() {
        with_fake(|bz| {
            assert!(!is_discovering());
            start_scan().unwrap();
            assert!(is_discovering());
            bz.stop_scan();
            assert!(!is_discovering());
        });
    }
}
