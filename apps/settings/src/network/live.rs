//! BL597: cached NetworkManager D-Bus state; no IPC in the painter.
use super::{NetworkStatus, WifiError, WifiNetwork};
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::mpsc,
    time::{Duration, Instant},
};
use zbus::{
    zvariant::{OwnedObjectPath, OwnedValue, Value},
    Connection, Proxy,
};
const NM: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
type Settings = HashMap<String, HashMap<String, OwnedValue>>;

/// BL9652: the longest self-authored failure message the worker shows inline in the pane (see the worker's
/// error branch); anything longer is treated as a D-Bus body and replaced by the generic wording.
const INLINE_DETAIL_MAX: usize = 160;

/// BL9652: the first non-empty line of a command's stderr, trimmed and capped at 120 chars so the pane shows
/// the real refusal ("Error: …: not authorized") in one line without dragging in the rest of the banner.
/// None when there is no usable line.
fn stderr_first_line(stderr: &str) -> Option<String> {
    stderr
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| l.chars().take(120).collect())
}

/// BL9652: the message the worker shows inline when an action fails: a short `zbus::Error::Failure` is a message
/// this module wrote for the owner (the nmcli refusal, "Password required for this network", …) and is shown as is;
/// method errors, timeouts and anything longer are D-Bus bodies and get the generic wording (the caller's job).
fn inline_detail(e: &zbus::Error) -> Option<String> {
    match e {
        zbus::Error::Failure(m) if m.chars().count() <= INLINE_DETAIL_MAX => Some(m.clone()),
        _ => None,
    }
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub status: NetworkStatus,
    pub networks: Vec<WifiNetwork>,
    /// BL2559: the networks that ask for 802.1X (WPA-Enterprise): joining one opens the enterprise dialog, not the password line.
    pub enterprise: Vec<String>,
    pub saved: Vec<String>,
    pub adapter: bool,
    pub available: bool,
    pub pending: bool,
    pub message: Option<String>,
    /// BL1971: the network whose connect is in flight: its row is marked pending.
    pub connecting: Option<String>,
    /// BL1971: the network whose connect failed, and why: shown inside its row.
    pub failed: Option<(String, String)>,
    /// BL2133: the pane's worker died: the pane shows a scoped error with Retry until the worker is restarted.
    pub stopped: bool,
}
// Secrets intentionally do not implement Debug and never enter action names.
pub enum Action {
    Refresh,
    Radio(bool),
    Connect(String, String),
    Disconnect,
    Forget(String),
    /// BL2133: tests: the worker dies mid-run.
    #[cfg(test)]
    Crash,
}
struct Worker {
    tx: mpsc::Sender<(u64, Action)>,
    rx: mpsc::Receiver<(u64, Snapshot)>,
}
#[derive(Default)]
struct Model {
    worker: Option<Worker>,
    snapshot: Snapshot,
    sequence: u64,
    #[cfg(test)]
    address: Option<String>,
}
thread_local! { static MODEL: RefCell<Model> = RefCell::new(Model::default()); }

pub fn snapshot() -> Snapshot {
    ensure();
    poll(false);
    MODEL.with(|m| m.borrow().snapshot.clone())
}
pub fn poll(visible: bool) -> bool {
    if visible {
        ensure();
    }
    MODEL.with(|m| {
        let mut m = m.borrow_mut();
        let mut changed = false;
        while let Some(worker) = &m.worker {
            match worker.rx.try_recv() {
                Ok((sequence, snapshot)) => {
                    if sequence >= m.sequence {
                        m.snapshot = snapshot;
                        changed = true;
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    m.snapshot.pending = false;
                    m.snapshot.available = false;
                    m.snapshot.stopped = true;
                    m.snapshot.message = Some("The network worker stopped unexpectedly.".into());
                    m.worker = None;
                    changed = true;
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        changed
    })
}
fn ensure() {
    MODEL.with(|m| {
        let mut m = m.borrow_mut();
        // BL2133: a stopped worker stays stopped until the pane's Retry
        if m.worker.is_some() || m.snapshot.stopped {
            return;
        }
        #[cfg(test)]
        if m.address.is_none() {
            return;
        }
        #[cfg(test)]
        let address = m.address.clone();
        #[cfg(not(test))]
        let address: Option<String> = None;
        m.sequence = 0;
        let (tx, requests) = mpsc::channel();
        let (updates, rx) = mpsc::channel();
        m.snapshot.pending = true;
        m.snapshot.message = Some("Checking network service…".into());
        std::thread::spawn(move || worker(address, requests, updates));
        m.worker = Some(Worker { tx, rx });
    });
}
/// BL2133: start the worker again after it stopped (the pane's Retry).
pub fn retry() {
    MODEL.with(|m| {
        let mut m = m.borrow_mut();
        m.worker = None;
        m.snapshot = Snapshot::default();
    });
    ensure();
}
#[cfg(test)]
pub fn crash_worker() {
    MODEL.with(|m| {
        if let Some(w) = &m.borrow().worker {
            let _ = w.tx.send((0, Action::Crash));
        }
    });
}
pub fn request(action: Action) -> Result<(), WifiError> {
    let connect_target = match &action {
        Action::Connect(ssid, _) => Some(ssid.clone()),
        _ => None,
    };
    ensure();
    poll(false);
    MODEL.with(|m| {
        let mut m = m.borrow_mut();
        if m.snapshot.pending {
            return Err(WifiError::Other(
                "A network request is already in progress.".into(),
            ));
        }
        let sequence = m.sequence.wrapping_add(1);
        let worker = m
            .worker
            .as_ref()
            .ok_or_else(|| WifiError::DbusUnavailable("NetworkManager unavailable".into()))?;
        worker
            .tx
            .send((sequence, action))
            .map_err(|_| WifiError::DbusUnavailable("NetworkManager unavailable".into()))?;
        m.sequence = sequence;
        m.snapshot.pending = true;
        m.snapshot.message = Some("Updating network…".into());
        m.snapshot.failed = None;
        if let Some(ssid) = connect_target {
            m.snapshot.connecting = Some(ssid);
        }
        Ok(())
    })
}
#[cfg(test)]
pub fn use_bus(address: Option<String>) {
    MODEL.with(|m| {
        *m.borrow_mut() = Model {
            address,
            ..Default::default()
        }
    });
}
fn worker(
    address: Option<String>,
    requests: mpsc::Receiver<(u64, Action)>,
    updates: mpsc::Sender<(u64, Snapshot)>,
) {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    let mut backend: Option<Backend> = None;
    let mut first = true;
    let mut sequence = 0;
    let mut connecting: Option<(String, Instant)> = None;
    let mut action_error: Option<String> = None;
    loop {
        let action = if first {
            first = false;
            Some(Action::Refresh)
        } else {
            match requests.recv_timeout(Duration::from_secs(2)) {
                Ok((id, a)) => {
                    sequence = id;
                    Some(a)
                }
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        };
        #[cfg(test)]
        if matches!(action, Some(Action::Crash)) {
            panic!("BL2133: the worker was killed");
        }
        if action.is_some() {
            action_error = None;
        }
        let is_connect = matches!(&action, Some(Action::Connect(..)));
        let target = if let Some(Action::Connect(ssid, _)) = &action {
            Some(ssid.clone())
        } else {
            None
        };
        let result = runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(6), async {
                if backend.is_none() {
                    let connection = if let Some(address) = &address {
                        zbus::connection::Builder::address(address.as_str())?
                            .build()
                            .await?
                    } else {
                        Connection::system().await?
                    };
                    backend = Some(Backend { connection });
                }
                let b = backend.as_ref().unwrap();
                if let Some(action) = action {
                    b.action(action).await?;
                }
                b.read().await
            })
            .await
        });
        let mut snapshot = match result {
            Ok(Ok(s)) => s,
            error => {
                // Do not include D-Bus bodies or passwords in errors/logging.
                let mut s = Snapshot::default();
                if let Some(b) = &backend {
                    if let Ok(Ok(current)) = runtime.block_on(async {
                        tokio::time::timeout(Duration::from_secs(3), b.read()).await
                    }) {
                        s = current;
                    }
                }
                // BL9652 (settings/network-pane-wifi): when the action itself answers with a short message this
                // module wrote (zbus::Error::Failure — e.g. the nmcli refusal of the radio fallback below), that
                // real reason is shown inline in the pane instead of the generic wording. D-Bus bodies, method
                // errors and timeouts keep the generic message, so no password or D-Bus body ever leaks.
                let detail = match &error {
                    Ok(Err(e)) => inline_detail(e),
                    _ => None,
                };
                s.message = Some(match detail {
                    Some(m) => m,
                    None => {
                        if s.available {
                            "Network request failed. Check the password or permissions and retry."
                        } else {
                            "NetworkManager is unavailable. Check that the network service is running."
                        }
                        .to_string()
                    }
                });
                if s.available {
                    action_error = s.message.clone();
                    // BL1971: a failed connect belongs to the network's row
                    if let (true, Some(ssid)) = (is_connect, target.clone()) {
                        s.failed = s.message.clone().map(|m| (ssid, m));
                    }
                }
                connecting = None;
                s
            }
        };
        // Unmanaged Ethernet (e.g. ifupdown) remains visible even when NM does
        // not own it. Read kernel facts on the worker, never during painting.
        #[cfg(not(test))]
        if !snapshot.status.wired_connected {
            let (iface, ip, speed, mac) = super::detect_wired_connection();
            if iface.is_some() {
                snapshot.status.wired_connected = true;
                snapshot.status.wired_interface = iface;
                snapshot.status.wired_ip = ip;
                snapshot.status.wired_speed = speed;
                snapshot.status.wired_mac = mac;
            }
        }
        if is_connect && snapshot.message.is_none() {
            connecting = target.map(|ssid| (ssid, Instant::now()));
        }
        if let Some((ssid, since)) = &connecting {
            if snapshot.status.connected_ssid.as_ref() == Some(ssid) {
                connecting = None;
            } else if since.elapsed() > Duration::from_secs(20) {
                snapshot.message =
                    Some("Connection was not confirmed. Check the password and try again.".into());
                action_error = snapshot.message.clone();
                snapshot.failed = Some((ssid.clone(), "Connection was not confirmed. Check the password and try again.".into()));
                connecting = None;
            } else {
                snapshot.pending = true;
                snapshot.connecting = Some(ssid.clone());
                snapshot.message = Some(format!("Connecting to {ssid}…"));
            }
        }
        if snapshot.available && !snapshot.pending {
            if let Some(error) = &action_error {
                snapshot.message = Some(error.clone());
            }
        }
        if updates.send((sequence, snapshot)).is_err() {
            break;
        }
    }
}

pub struct Backend {
    pub connection: Connection,
}
async fn proxy<'a>(
    connection: &'a Connection,
    path: &'a str,
    interface: &'static str,
) -> zbus::Result<Proxy<'a>> {
    Proxy::new(connection, NM, path, interface).await
}
fn text(value: &OwnedValue) -> Option<String> {
    String::try_from(value.try_clone().ok()?).ok()
}
fn bytes(value: &OwnedValue) -> Option<Vec<u8>> {
    Vec::<u8>::try_from(value.try_clone().ok()?).ok()
}
fn value(v: Value<'_>) -> OwnedValue {
    v.try_to_owned().expect("plain NM setting values are owned")
}
struct Ap {
    path: OwnedObjectPath,
    device: OwnedObjectPath,
    network: WifiNetwork,
    /// BL9883: the AP's key-management word (RsnFlags | WpaFlags).
    key_mgmt: u32,
    /// BL9883: the AP's Flags word (bit 1 = privacy).
    flags: u32,
}
/// BL9883: the Wi-Fi facts (security bits per SSID, band, device types) of the last read, so the pane and the join
/// dialog read one consistent view. The worker writes it; `super::wifi_data` decides what the pane shows.
thread_local! { static CACHE: RefCell<Option<super::wifi_data::WifiInfo>> = const { RefCell::new(None) }; }

/// BL9883: the Wi-Fi facts of the last read.
pub fn wifi_info() -> super::wifi_data::WifiInfo {
    CACHE.with(|c| c.borrow().clone()).unwrap_or_default()
}

/// BL9883: the band a channel frequency (MHz) belongs to.
pub fn band_name(freq_mhz: u32) -> &'static str {
    match freq_mhz {
        0..2500 => "2.4 GHz",
        2500..=5925 => "5 GHz",
        _ => "6 GHz",
    }
}

impl Backend {
    async fn devices(&self) -> zbus::Result<Vec<OwnedObjectPath>> {
        proxy(&self.connection, ROOT, NM)
            .await?
            .call("GetDevices", &())
            .await
    }
    async fn profiles(&self) -> zbus::Result<Vec<(String, OwnedObjectPath)>> {
        let settings = proxy(
            &self.connection,
            "/org/freedesktop/NetworkManager/Settings",
            "org.freedesktop.NetworkManager.Settings",
        )
        .await?;
        let paths: Vec<OwnedObjectPath> = settings.call("ListConnections", &()).await?;
        let mut profiles = Vec::new();
        for path in paths {
            let p = proxy(
                &self.connection,
                path.as_str(),
                "org.freedesktop.NetworkManager.Settings.Connection",
            )
            .await?;
            let Ok(config) = p.call::<_, _, Settings>("GetSettings", &()).await else {
                continue;
            };
            if let Some(ssid) = config
                .get("802-11-wireless")
                .and_then(|w| w.get("ssid"))
                .and_then(bytes)
            {
                profiles.push((String::from_utf8_lossy(&ssid).into_owned(), path));
            }
        }
        Ok(profiles)
    }
    async fn access_points(&self) -> zbus::Result<Vec<Ap>> {
        let mut aps = Vec::new();
        for device in self.devices().await? {
            let d = proxy(
                &self.connection,
                device.as_str(),
                "org.freedesktop.NetworkManager.Device",
            )
            .await?;
            if d.get_property::<u32>("DeviceType").await? != 2 {
                continue;
            }
            let w = proxy(
                &self.connection,
                device.as_str(),
                "org.freedesktop.NetworkManager.Device.Wireless",
            )
            .await?;
            let paths: Vec<OwnedObjectPath> = w.call("GetAllAccessPoints", &()).await?;
            let active: OwnedObjectPath = w.get_property("ActiveAccessPoint").await?;
            let connected = d.get_property::<u32>("State").await? == 100;
            for path in paths {
                let p = proxy(
                    &self.connection,
                    path.as_str(),
                    "org.freedesktop.NetworkManager.AccessPoint",
                )
                .await?;
                let ssid: Vec<u8> = p.get_property("Ssid").await?;
                if ssid.is_empty() || ssid.len() > 32 {
                    continue;
                }
                let ssid = String::from_utf8_lossy(&ssid).into_owned();
                if ssid.chars().any(char::is_control) {
                    continue;
                }
                let signal = p.get_property::<u8>("Strength").await?.min(100);
                let flags = p.get_property::<u32>("Flags").await?;
                let key_mgmt = p.get_property::<u32>("RsnFlags").await?
                    | p.get_property::<u32>("WpaFlags").await?;
                aps.push(Ap {
                    network: WifiNetwork {
                        ssid,
                        signal_strength: signal,
                        secured: flags & 1 != 0 || key_mgmt != 0,
                        connected: connected && active == path,
                        key_mgmt,
                    },
                    device: device.clone(),
                    path,
                    key_mgmt,
                    flags,
                });
            }
        }
        aps.sort_by_key(|a| std::cmp::Reverse(a.network.signal_strength));
        Ok(aps)
    }
    async fn ip(&self, device: &Proxy<'_>) -> Option<String> {
        let path: OwnedObjectPath = device.get_property("Ip4Config").await.ok()?;
        if path.as_str() == "/" {
            return None;
        }
        let p = proxy(
            &self.connection,
            path.as_str(),
            "org.freedesktop.NetworkManager.IP4Config",
        )
        .await
        .ok()?;
        let addresses: Vec<HashMap<String, OwnedValue>> =
            p.get_property("AddressData").await.ok()?;
        addresses.first()?.get("address").and_then(text)
    }
    pub async fn read(&self) -> zbus::Result<Snapshot> {
        let root = proxy(&self.connection, ROOT, NM).await?;
        let mut snapshot = Snapshot {
            available: true,
            ..Default::default()
        };
        snapshot.status.wifi_enabled = root.get_property("WirelessEnabled").await?;
        for device in self.devices().await? {
            let p = proxy(
                &self.connection,
                device.as_str(),
                "org.freedesktop.NetworkManager.Device",
            )
            .await?;
            let kind = p.get_property::<u32>("DeviceType").await?;
            snapshot.adapter |= kind == 2;
            if p.get_property::<u32>("State").await? != 100 {
                continue;
            }
            if kind == 1 {
                snapshot.status.wired_connected = true;
                snapshot.status.wired_ip = self.ip(&p).await;
                snapshot.status.wired_interface = p.get_property("Interface").await.ok();
                let wired = proxy(
                    &self.connection,
                    device.as_str(),
                    "org.freedesktop.NetworkManager.Device.Wired",
                )
                .await?;
                snapshot.status.wired_speed = wired.get_property("Speed").await.ok();
            } else if kind == 2 {
                snapshot.status.ip_address = self.ip(&p).await;
            }
        }
        if !snapshot.adapter {
            snapshot.status.wifi_enabled = false;
        }
        // BL9883: the Wi-Fi pane's own facts — the devices' types (tethering), the access points' security bits, the
        // connected network's band — read here on the worker, never during painting.
        let mut key_mgmt = HashMap::new();
        let mut devices = Vec::new();
        for device in self.devices().await? {
            let p = proxy(&self.connection, device.as_str(), "org.freedesktop.NetworkManager.Device").await?;
            if let Ok(kind) = p.get_property::<u32>("DeviceType").await {
                devices.push(kind);
            }
        }
        let aps = self.access_points().await?;
        let mut band = None;
        for ap in aps.iter() {
            // The strongest signal of an SSID decides how its protection is read.
            key_mgmt
                .entry(ap.network.ssid.clone())
                .and_modify(|b: &mut u32| *b = (*b).max(ap.key_mgmt))
                .or_insert(ap.key_mgmt);
            if ap.network.connected && band.is_none() {
                if let Ok(freq) = proxy(
                    &self.connection,
                    ap.path.as_str(),
                    "org.freedesktop.NetworkManager.AccessPoint",
                )
                .await?
                .get_property::<u32>("Frequency")
                .await
                {
                    band = Some(band_name(freq));
                }
            }
            if ap.network.connected {
                snapshot.status.connected_ssid = Some(ap.network.ssid.clone());
            }
            // KEY_MGMT_802_1X of NetworkManager's RSN and WPA flags
            if ap.key_mgmt & 0x200 != 0 && !snapshot.enterprise.contains(&ap.network.ssid) {
                snapshot.enterprise.push(ap.network.ssid.clone());
            }
            if let Some(old) = snapshot
                .networks
                .iter_mut()
                .find(|n| n.ssid == ap.network.ssid && n.secured == ap.network.secured)
            {
                old.connected |= ap.network.connected;
                old.key_mgmt = old.key_mgmt.max(ap.key_mgmt);
            } else {
                let mut network = ap.network.clone();
                network.key_mgmt = ap.key_mgmt;
                snapshot.networks.push(network);
            }
        }
        snapshot.saved = self
            .profiles()
            .await?
            .into_iter()
            .map(|(ssid, _)| ssid)
            .collect();
        snapshot.saved.sort();
        snapshot.saved.dedup();
        let info = super::wifi_data::WifiInfo {
            snap: snapshot.clone(),
            key_mgmt,
            band,
            devices,
        };
        CACHE.with(|c| *c.borrow_mut() = Some(info));
        Ok(snapshot)
    }

    async fn disconnect_devices(&self) -> zbus::Result<()> {
        for device in self.devices().await? {
            let d = proxy(
                &self.connection,
                device.as_str(),
                "org.freedesktop.NetworkManager.Device",
            )
            .await?;
            if d.get_property::<u32>("DeviceType").await? == 2
                && d.get_property::<u32>("State").await? != 30
            {
                d.call::<_, _, ()>("Disconnect", &()).await?;
            }
        }
        Ok(())
    }
    pub async fn action(&self, action: Action) -> zbus::Result<()> {
        let root = proxy(&self.connection, ROOT, NM).await?;
        match action {
            #[cfg(test)]
            Action::Crash => panic!("BL2133: the worker was killed"),
            Action::Refresh => {
                for device in self.devices().await? {
                    let d = proxy(
                        &self.connection,
                        device.as_str(),
                        "org.freedesktop.NetworkManager.Device",
                    )
                    .await?;
                    if d.get_property::<u32>("DeviceType").await? == 2 {
                        let w = proxy(
                            &self.connection,
                            device.as_str(),
                            "org.freedesktop.NetworkManager.Device.Wireless",
                        )
                        .await?;
                        // A denied scan must not hide already cached access points.
                        let _: zbus::Result<()> = w
                            .call("RequestScan", &(HashMap::<String, OwnedValue>::new(),))
                            .await;
                    }
                }
            }
            // BL9652 (settings/network-wifi-polkit): fall back to nmcli when
            // the D-Bus set_property fails (typically InteractiveAuthorization
            // denied or no polkit agent). nmcli invokes the same polkit action
            // but surfaces the prompt correctly through graphical agents.
            // BL9652 (owner: "could not turn Wi-Fi on"): when nmcli also refuses
            // (polkit "not authorized"), its real reason is returned as a short
            // Failure — the worker shows it inline in the pane — instead of the
            // refusal being swallowed and the switch silently snapping back.
            Action::Radio(on) => {
                if root.set_property("WirelessEnabled", on).await.is_err() {
                    let state = if on { "on" } else { "off" };
                    match std::process::Command::new("nmcli").args(["radio", "wifi", state]).output() {
                        Err(cmd) => {
                            return Err(zbus::Error::Failure(format!("nmcli radio wifi {state} failed: {cmd}")));
                        }
                        Ok(out) if out.status.success() => {}
                        Ok(out) => {
                            let reason = stderr_first_line(&String::from_utf8_lossy(&out.stderr));
                            return Err(match reason {
                                Some(reason) => zbus::Error::Failure(format!("NetworkManager refused the Wi-Fi change ({state}): {reason}")),
                                None => zbus::Error::Failure(format!("NetworkManager refused the Wi-Fi change ({state}).")),
                            });
                        }
                    }
                }
            }
            Action::Disconnect => self.disconnect_devices().await?,
            Action::Forget(ssid) => {
                if self.read().await?.status.connected_ssid.as_ref() == Some(&ssid) {
                    self.disconnect_devices().await?;
                }
                for (name, path) in self.profiles().await? {
                    if name == ssid {
                        proxy(
                            &self.connection,
                            path.as_str(),
                            "org.freedesktop.NetworkManager.Settings.Connection",
                        )
                        .await?
                        .call::<_, _, ()>("Delete", &())
                        .await?;
                    }
                }
            }
            Action::Connect(ssid, password) => {
                let ap = self
                    .access_points()
                    .await?
                    .into_iter()
                    .find(|a| a.network.ssid == ssid)
                    .ok_or_else(|| zbus::Error::Failure("Network no longer available".into()))?;
                if let Some((_, profile)) = self
                    .profiles()
                    .await?
                    .into_iter()
                    .find(|(name, _)| *name == ssid)
                {
                    // BL9109: always ensure key-mgmt is present on the profile before
                    // activation. A profile saved without key-mgmt (e.g. from a prior
                    // buggy connect or external tool) cannot be activated by NM and
                    // produces "property is missing" errors. When a password is supplied
                    // we also update psk; when no password is supplied we still patch
                    // key-mgmt so re-activation of an existing saved connection works.
                    let p = proxy(
                        &self.connection,
                        profile.as_str(),
                        "org.freedesktop.NetworkManager.Settings.Connection",
                    )
                    .await?;
                    let mut settings: Settings = p.call("GetSettings", &()).await?;
                    let needs_key_mgmt = settings
                        .get("802-11-wireless-security")
                        .and_then(|sec| sec.get("key-mgmt"))
                        .is_none();
                    if !password.is_empty() || (needs_key_mgmt && ap.network.secured) {
                        let security = settings
                            .entry("802-11-wireless-security".into())
                            .or_default();
                        // Default to wpa-psk for any secured network; prefer sae only
                        // when the AP explicitly advertises it (0x400) without wpa-psk.
                        let key_mgmt = if ap.network.key_mgmt & 0x400 != 0 && ap.network.key_mgmt & 0x100 == 0 {
                            "sae"
                        } else {
                            "wpa-psk"
                        };
                        security.insert("key-mgmt".into(), value(Value::from(key_mgmt)));
                        if !password.is_empty() {
                            security.insert("psk".into(), value(Value::from(password.as_str())));
                            security.insert("psk-flags".into(), OwnedValue::from(0u32));
                        }
                        p.call::<_, _, ()>("Update", &(settings,)).await?;
                    }
                    let _: OwnedObjectPath = root
                        .call("ActivateConnection", &(profile, ap.device, ap.path))
                        .await?;
                } else {
                    let mut settings = Settings::new();
                    let uuid = std::fs::read_to_string("/proc/sys/kernel/random/uuid")
                        .map_err(|_| zbus::Error::Failure("Cannot create connection ID".into()))?;
                    settings.insert(
                        "connection".into(),
                        HashMap::from([
                            ("id".into(), value(Value::from(ssid.as_str()))),
                            ("uuid".into(), value(Value::from(uuid.trim()))),
                            ("type".into(), value(Value::from("802-11-wireless"))),
                        ]),
                    );
                    settings.insert(
                        "802-11-wireless".into(),
                        HashMap::from([
                            ("ssid".into(), value(Value::from(ssid.as_bytes().to_vec()))),
                            ("mode".into(), value(Value::from("infrastructure"))),
                        ]),
                    );
                    for group in ["ipv4", "ipv6"] {
                        settings.insert(
                            group.into(),
                            HashMap::from([("method".into(), value(Value::from("auto")))]),
                        );
                    }
                    if ap.network.secured {
                        if password.is_empty() {
                            return Err(zbus::Error::Failure(
                                "Password required for this network".into(),
                            ));
                        }
                        // BL9109: default to wpa-psk for any secured network. Only
                        // prefer sae when the AP explicitly advertises it (0x400)
                        // without wpa-psk (0x100). Previously, networks whose RSN/WPA
                        // flags did not include either bit were rejected even though
                        // they were WPA2/WPA3, producing no profile at all.
                        let key_mgmt = if ap.network.key_mgmt & 0x400 != 0 && ap.network.key_mgmt & 0x100 == 0 {
                            "sae"
                        } else {
                            "wpa-psk"
                        };
                        settings.insert(
                            "802-11-wireless-security".into(),
                            HashMap::from([
                                ("key-mgmt".into(), value(Value::from(key_mgmt))),
                                ("psk".into(), value(Value::from(password.as_str()))),
                            ]),
                        );
                    }
                    let _: (OwnedObjectPath, OwnedObjectPath) = root
                        .call("AddAndActivateConnection", &(settings, ap.device, ap.path))
                        .await?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod bl597_async_tests {
    use super::*;
    #[test]
    fn bl597_stale_poll_cannot_clear_a_new_action_pending_state() {
        let (tx, requests) = mpsc::channel();
        let (updates, rx) = mpsc::channel();
        MODEL.with(|m| {
            *m.borrow_mut() = Model {
                worker: Some(Worker { tx, rx }),
                ..Default::default()
            }
        });
        request(Action::Radio(false)).unwrap();
        let (id, _) = requests.recv().unwrap();
        updates.send((id - 1, Snapshot::default())).unwrap();
        poll(false);
        assert!(
            MODEL.with(|m| m.borrow().snapshot.pending),
            "old poll cannot re-enable controls during an action"
        );
        updates.send((id, Snapshot::default())).unwrap();
        poll(false);
        assert!(!MODEL.with(|m| m.borrow().snapshot.pending));
        use_bus(None);
    }
}

/// BL1735: what the wired editor asks of NetworkManager.
pub enum WiredOp {
    Read,
    Write(super::wired::Ipv4),
}

/// Run one wired-IPv4 operation against NetworkManager and wait for it (a short, bounded call: the pane edits one field at a
/// time and shows the owner's answer at once).
pub fn wired_blocking(op: WiredOp) -> Result<Option<super::wired::Ipv4>, String> {
    #[cfg(test)]
    let address = MODEL.with(|m| m.borrow().address.clone());
    #[cfg(not(test))]
    let address: Option<String> = None;
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(5), async {
            let connection = if let Some(address) = &address {
                zbus::connection::Builder::address(address.as_str())?.build().await?
            } else {
                Connection::system().await?
            };
            let b = Backend { connection };
            match op {
                WiredOp::Read => b.wired_ipv4().await,
                WiredOp::Write(cfg) => b.set_wired_ipv4(&cfg).await.map(|_| None),
            }
        })
        .await
        .map_err(|_| "NetworkManager did not answer in time.".to_string())?
        .map_err(|e| match e {
            zbus::Error::MethodError(_, Some(msg), _) => format!("NetworkManager refused the change: {msg}"),
            zbus::Error::MethodError(name, None, _) => format!("NetworkManager refused the change ({name})."),
            other => format!("NetworkManager could not be reached: {other}"),
        })
    })
}

impl Backend {
    /// The wired connection's profile: its path and settings.
    async fn wired_profile(&self) -> zbus::Result<Option<(OwnedObjectPath, Settings)>> {
        let settings = proxy(&self.connection, "/org/freedesktop/NetworkManager/Settings", "org.freedesktop.NetworkManager.Settings").await?;
        let paths: Vec<OwnedObjectPath> = settings.call("ListConnections", &()).await?;
        for path in paths {
            let p = proxy(&self.connection, path.as_str(), "org.freedesktop.NetworkManager.Settings.Connection").await?;
            let Ok(config) = p.call::<_, _, Settings>("GetSettings", &()).await else { continue };
            let kind = config.get("connection").and_then(|c| c.get("type")).and_then(text);
            if kind.as_deref() == Some("802-3-ethernet") {
                return Ok(Some((path, config)));
            }
        }
        Ok(None)
    }

    async fn wired_ipv4(&self) -> zbus::Result<Option<super::wired::Ipv4>> {
        let Some((_, config)) = self.wired_profile().await? else { return Ok(None) };
        let ip = config.get("ipv4");
        let method = ip.and_then(|g| g.get("method")).and_then(text).unwrap_or_else(|| "auto".into());
        let mut cfg = super::wired::Ipv4 { manual: method == "manual", ..Default::default() };
        if let Some(g) = ip {
            if let Some(list) = g.get("address-data").and_then(|v| Vec::<HashMap<String, OwnedValue>>::try_from(v.try_clone().ok()?).ok()) {
                if let Some(first) = list.first() {
                    cfg.address = first.get("address").and_then(text).unwrap_or_default();
                    cfg.prefix = first.get("prefix").and_then(|v| u32::try_from(v.try_clone().ok()?).ok()).map(|p| p.to_string()).unwrap_or_default();
                }
            }
            cfg.gateway = g.get("gateway").and_then(text).unwrap_or_default();
            if let Some(dns) = g.get("dns-data").and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok()) {
                cfg.dns = dns.join(", ");
            }
        }
        Ok(Some(cfg))
    }

    async fn set_wired_ipv4(&self, cfg: &super::wired::Ipv4) -> zbus::Result<()> {
        let Some((path, mut config)) = self.wired_profile().await? else {
            return Err(zbus::Error::Failure("No wired connection profile".into()));
        };
        let mut ip: HashMap<String, OwnedValue> = HashMap::new();
        if cfg.manual {
            let prefix: u32 = cfg.prefix.trim().parse().map_err(|_| zbus::Error::Failure("Invalid prefix".into()))?;
            ip.insert("method".into(), value(Value::from("manual")));
            let entry: HashMap<String, Value<'_>> = HashMap::from([
                ("address".to_string(), Value::from(cfg.address.trim().to_string())),
                ("prefix".to_string(), Value::from(prefix)),
            ]);
            ip.insert("address-data".into(), value(Value::from(vec![entry])));
            if !cfg.gateway.trim().is_empty() {
                ip.insert("gateway".into(), value(Value::from(cfg.gateway.trim().to_string())));
            }
        } else {
            ip.insert("method".into(), value(Value::from("auto")));
        }
        let dns: Vec<String> = cfg.dns.split(',').map(|d| d.trim().to_string()).filter(|d| !d.is_empty()).collect();
        if !dns.is_empty() {
            ip.insert("dns-data".into(), value(Value::from(dns)));
        }
        config.insert("ipv4".into(), ip);
        proxy(&self.connection, path.as_str(), "org.freedesktop.NetworkManager.Settings.Connection")
            .await?
            .call::<_, _, ()>("Update", &(config,))
            .await
    }
}

#[cfg(test)]
mod bl9652_tests {
    use super::*;

    /// BL9652 (owner: "could not turn Wi-Fi on"): when polkit refuses the radio change, nmcli's real reason
    /// reaches the pane — its first non-empty stderr line, capped, never the raw banner.
    #[test]
    fn bl9652_the_nmcli_refusal_reaches_the_pane_as_one_capped_line() {
        let stderr = "\nError: org.freedesktop.NetworkManager.Enable: not authorized\npolkit dropped the request\n";
        assert_eq!(stderr_first_line(stderr).as_deref(), Some("Error: org.freedesktop.NetworkManager.Enable: not authorized"));
        assert_eq!(stderr_first_line("   \n\t\n"), None, "nothing usable: no invented reason");
        let long = "x".repeat(400);
        assert_eq!(stderr_first_line(&long).map(|s| s.chars().count()), Some(120));
        // the refusal becomes a short Failure the worker shows inline (<= INLINE_DETAIL_MAX)
        let reason = stderr_first_line(stderr).unwrap();
        let expected = format!("NetworkManager refused the Wi-Fi change (on): {reason}");
        let refusal = zbus::Error::Failure(expected.clone());
        assert_eq!(inline_detail(&refusal).as_deref(), Some(expected.as_str()));
    }

    /// BL9652: only short self-authored Failures are shown inline; D-Bus method errors and oversized bodies are not.
    #[test]
    fn bl9652_only_short_authored_failures_go_inline() {
        let short = zbus::Error::Failure("NetworkManager refused the Wi-Fi change (on).".into());
        assert_eq!(inline_detail(&short).as_deref(), Some("NetworkManager refused the Wi-Fi change (on)."));
        let long = zbus::Error::Failure("y".repeat(INLINE_DETAIL_MAX + 1));
        assert!(inline_detail(&long).is_none(), "an oversized body is not shown inline");
        assert!(inline_detail(&zbus::Error::InvalidReply).is_none(), "a D-Bus protocol error keeps the generic wording");
    }

    /// BL9652 (fix item 1): the desktop package ships the polkit rule that lets the owner's local, active session
    /// change NetworkManager state — the autologin case polkit denied on PC5 — and only those four actions.
    #[test]
    fn bl9652_the_desktop_package_ships_a_narrow_polkit_rule_for_local_sessions() {
        let rule = include_str!("../../../../image/polkit/rules.d/50-sankasi-local-network.rules");
        let code: String = rule.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        assert!(code.contains("subject.local") && code.contains("subject.active"), "only a local, active session");
        let actions: Vec<&str> = code.match_indices("org.freedesktop.").map(|(i, _)| code[i..].split('"').next().unwrap()).collect();
        assert_eq!(actions, [
            "org.freedesktop.NetworkManager.wifi.scan",
            "org.freedesktop.NetworkManager.enable-disable-wifi",
            "org.freedesktop.NetworkManager.settings.modify.system",
            "org.freedesktop.NetworkManager.network-control",
        ], "only these four actions, no wildcard");
        assert!(!code.contains("startsWith") && !code.contains("indexOf"), "no prefix wildcard over NetworkManager");
        let build = include_str!("../../../../image/build-deb.sh");
        let desktop = &build[..build.find("build_deb \"sankasi-desktop\"").expect("the desktop package")];
        assert!(desktop.contains("polkit/rules.d/50-sankasi-local-network.rules\" \"$STG/usr/share/polkit-1/rules.d/50-sankasi-local-network.rules\""), "sankasi-desktop installs the rule");
    }
}
