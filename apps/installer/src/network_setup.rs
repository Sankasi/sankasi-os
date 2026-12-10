//! BL1217: live NetworkManager setup, kept separate from disk installation.
//! nmcli's documented passwd-file interface keeps Wi-Fi secrets out of argv/logs:
//! https://networkmanager.dev/docs/api/latest/nmcli.html
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::io::Write;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Security {
    Open,
    Personal,
    Sae,
    Enterprise,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub interface: String,
    pub wifi: bool,
    pub connected: bool,
    pub available: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessPoint {
    pub interface: String,
    pub ssid: String,
    pub signal: u8,
    pub security: Security,
    pub active: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub devices: Vec<Device>,
    pub access_points: Vec<AccessPoint>,
    pub wifi_enabled: bool,
    pub notice: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Wired(String),
    Wifi {
        interface: String,
        ssid: String,
        security: Security,
    },
}
impl Target {
    pub fn interface(&self) -> &str {
        match self {
            Self::Wired(i) => i,
            Self::Wifi { interface, .. } => interface,
        }
    }
    pub fn label(&self) -> &str {
        match self {
            Self::Wired(i) => i,
            Self::Wifi { ssid, .. } => ssid,
        }
    }
    pub fn needs_password(&self) -> bool {
        matches!(
            self,
            Self::Wifi {
                security: Security::Personal | Security::Sae,
                ..
            }
        )
    }
}
impl Snapshot {
    pub fn targets(&self) -> Vec<Target> {
        self.devices
            .iter()
            .filter(|d| !d.wifi && d.available)
            .map(|d| Target::Wired(d.interface.clone()))
            .chain(self.access_points.iter().map(|a| Target::Wifi {
                interface: a.interface.clone(),
                ssid: a.ssid.clone(),
                security: a.security.clone(),
            }))
            .collect()
    }
    pub fn connected(&self) -> bool {
        self.devices.iter().any(|d| d.connected)
    }
    pub fn target_connected(&self, target: &Target) -> bool {
        match target {
            Target::Wired(i) => self
                .devices
                .iter()
                .any(|d| &d.interface == i && d.connected),
            Target::Wifi {
                interface, ssid, ..
            } => self
                .access_points
                .iter()
                .any(|a| &a.interface == interface && &a.ssid == ssid && a.active),
        }
    }
    pub fn preview() -> Self {
        Self {
            devices: vec![
                Device {
                    interface: "enp1s0".into(),
                    wifi: false,
                    connected: false,
                    available: true,
                },
                Device {
                    interface: "wlan0".into(),
                    wifi: true,
                    connected: false,
                    available: true,
                },
            ],
            access_points: vec![
                AccessPoint {
                    interface: "wlan0".into(),
                    ssid: "Home Wi-Fi".into(),
                    signal: 88,
                    security: Security::Personal,
                    active: false,
                },
                AccessPoint {
                    interface: "wlan0".into(),
                    ssid: "Guest Wi-Fi".into(),
                    signal: 64,
                    security: Security::Open,
                    active: false,
                },
            ],
            wifi_enabled: true,
            notice: None,
        }
    }
}

/// Intentionally no Debug: this contains the installed connection's secret.
#[derive(Clone)]
pub struct Profile {
    uuid: String,
    key: String,
    keyfile: String,
}
impl Profile {
    pub fn uuid(&self) -> &str {
        &self.uuid
    }
    pub fn keyfile(&self) -> &str {
        &self.keyfile
    }
    fn new(target: &Target, password: &str, uuid: String) -> Self {
        let (kind, key, settings) = match target {
            Target::Wired(i) => ("ethernet", format!("wired:{i}"), "[ethernet]\n".to_string()),
            Target::Wifi {
                interface,
                ssid,
                security,
            } => {
                // Byte-list SSIDs retain UTF-8, colons and leading/trailing spaces.
                let bytes = ssid
                    .as_bytes()
                    .iter()
                    .map(|b| format!("{b};"))
                    .collect::<String>();
                let mut wifi = format!("[wifi]\nmode=infrastructure\nssid={bytes}\n");
                if matches!(security, Security::Personal | Security::Sae) {
                    wifi.push_str(&format!(
                        "security=802-11-wireless-security\n[wifi-security]\nkey-mgmt={}\npsk={}\npsk-flags=0\n",
                        if *security == Security::Sae {
                            "sae"
                        } else {
                            "wpa-psk"
                        },
                        escape_keyfile(password)
                    ));
                }
                ("wifi", format!("wifi:{interface}:{ssid}"), wifi)
            }
        };
        // BL4408: no interface-name: the installed system may name the adapter differently (another driver, a USB dongle moved), and a
        // profile pinned to the live session's name would never come up there
        let keyfile=format!("[connection]\nid=Sankasi installer {}\nuuid={}\ntype={kind}\nautoconnect=true\n{settings}[ipv4]\nmethod=auto\n[ipv6]\nmethod=auto\n",escape_keyfile(target.label()),uuid);
        Self { uuid, key, keyfile }
    }
}
fn escape_keyfile(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\\' => "\\\\".into(),
            '\n' => "\\n".into(),
            '\r' => "\\r".into(),
            '\t' => "\\t".into(),
            ' ' => "\\s".into(),
            _ => c.to_string(),
        })
        .collect()
}

/// Requests never derive Debug, since Connect owns the typed password.
pub enum Request {
    Refresh,
    EnableWifi,
    Connect(Target, String),
}
pub struct Update {
    pub snapshot: Snapshot,
    pub profile: Option<Profile>,
}
#[derive(Default)]
pub struct Model {
    /// Optional early entry returns to disk selection; the regular wizard returns to Summary.
    pub early_setup: bool,
    pub snapshot: Snapshot,
    pub selected: Option<Target>,
    pub password: String,
    /// BL4472: whether the Wi-Fi password field shows its value in plain text.
    /// Toggled by the eye icon inside the field; defaults to masked.
    pub show_password: bool,
    pub busy: bool,
    /// BL4359: when the pending check or connection started: a check that never answers does not leave the screen busy for ever.
    pub busy_since: Option<std::time::Instant>,
    pub connecting: bool,
    pub message: Option<String>,
    pub pending: Option<Request>,
    pub profiles: Vec<Profile>,
}
impl Model {
    pub fn refresh(&mut self, enable: bool) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.busy_since = Some(std::time::Instant::now());
        self.connecting = false;
        self.message = None;
        self.pending = Some(if enable {
            Request::EnableWifi
        } else {
            Request::Refresh
        });
    }
    pub fn select(&mut self, index: usize) {
        if self.busy {
            return;
        }
        if let Some(target) = self.snapshot.targets().get(index).cloned() {
            if self.selected.as_ref() != Some(&target) {
                self.password.clear();
            }
            self.selected = Some(target);
            self.message = None;
        }
    }
    pub fn navigate(&mut self, delta: i32) {
        let list = self.snapshot.targets();
        if list.is_empty() {
            return;
        }
        let current = self
            .selected
            .as_ref()
            .and_then(|s| list.iter().position(|t| t == s))
            .map(|i| i as i32)
            .unwrap_or(if delta > 0 { -1 } else { 0 });
        self.select((current + delta).rem_euclid(list.len() as i32) as usize);
    }
    pub fn connect(&mut self) {
        if self.busy {
            return;
        }
        let Some(target) = self.selected.clone() else {
            self.message = Some("Choose Ethernet or a Wi-Fi network.".into());
            return;
        };
        if matches!(
            target,
            Target::Wifi {
                security: Security::Enterprise,
                ..
            }
        ) {
            self.message = Some("This network requires enterprise authentication.".into());
            return;
        }
        if target.needs_password() && self.password.is_empty() {
            self.message = Some("Enter the Wi-Fi password.".into());
            return;
        }
        self.busy = true;
        self.busy_since = Some(std::time::Instant::now());
        self.connecting = true;
        self.message = None;
        self.pending = Some(Request::Connect(target, std::mem::take(&mut self.password)));
    }
    /// BL4359: how long a scan or connection may take before the screen stops waiting for it.
    pub const BUSY_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);

    /// BL4359: clear the busy state of a check that has not answered within [`Self::BUSY_LIMIT`] (the list and the connected card come back, with a
    /// message and Refresh to try again). True when it changed something to redraw.
    pub fn watchdog(&mut self, now: std::time::Instant) -> bool {
        match self.busy_since {
            Some(since) if self.busy && now.saturating_duration_since(since) >= Self::BUSY_LIMIT => {
                self.busy = false;
                self.connecting = false;
                self.busy_since = None;
                self.pending = None;
                self.message = Some("The network check took too long. Choose Refresh to try again.".into());
                true
            }
            _ => false,
        }
    }

    pub fn apply(&mut self, result: Result<Update, String>, preview: bool) {
        self.busy = false;
        self.busy_since = None;
        self.connecting = false;
        match result {
            Ok(update) => {
                self.snapshot = update.snapshot;
                if let Some(profile) = update.profile {
                    self.profiles.retain(|p| p.key != profile.key);
                    self.profiles.push(profile);
                }
                self.message = if preview {
                    Some("Dry run: network changes are simulated.".into())
                } else {
                    self.snapshot.notice.clone()
                };
                if self
                    .selected
                    .as_ref()
                    .is_some_and(|s| !self.snapshot.targets().contains(s))
                {
                    self.selected = None;
                    self.password.clear();
                }
            }
            Err(error) => self.message = Some(error),
        }
    }
}

pub trait Commands {
    fn run(&mut self, args: &[String]) -> Result<String, String>;
}
pub struct SystemCommands;
impl SystemCommands {
    pub(crate) fn run_program(program: &std::path::Path, args: &[String]) -> Result<String, String> {
        let output = std::process::Command::new("timeout")
            .args([
                "--foreground",
                "--kill-after=2s",
                "30s",
            ])
            .arg(program)
            .args([
                "--wait",
                "20",
                "--colors",
                "no",
            ])
            .args(args)
            .env("LC_ALL", "C")
            .output()
            .map_err(|_| "Network service unavailable. You can continue offline.".to_string())?;
        if !output.status.success() {
            return Err(
                "Network request failed. Check the connection or password and try again.".into(),
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}
impl Commands for SystemCommands {
    fn run(&mut self, args: &[String]) -> Result<String, String> {
        Self::run_program(std::path::Path::new("nmcli"), args)
    }
}

pub struct Backend<C: Commands> {
    pub commands: C,
}
fn words(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| (*v).into()).collect()
}
impl<C: Commands> Backend<C> {
    pub fn snapshot(&mut self) -> Result<Snapshot, String> {
        let devices = self.commands.run(&words(&[
            "--terse",
            "--escape",
            "yes",
            "--fields",
            "DEVICE,TYPE,STATE",
            "device",
            "status",
        ]))?;
        let mut snapshot = Snapshot::default();
        for line in devices.lines() {
            let cols = fields(line);
            if cols.len() != 3
                || !valid_interface(&cols[0])
                || !matches!(cols[1].as_str(), "ethernet" | "wifi")
            {
                continue;
            }
            snapshot.devices.push(Device {
                interface: cols[0].clone(),
                wifi: cols[1] == "wifi",
                connected: cols[2] == "connected" || cols[2].starts_with("connected ("),
                available: !matches!(cols[2].as_str(), "unavailable" | "unmanaged"),
            });
        }
        snapshot.wifi_enabled = match self.commands.run(&words(&["radio", "wifi"])) {
            Ok(value) => value.trim() == "enabled",
            Err(_) => {
                snapshot.notice =
                    Some("Wi-Fi service unavailable. Ethernet remains available.".into());
                false
            }
        };
        if snapshot.wifi_enabled {
            for device in snapshot
                .devices
                .iter()
                .filter(|d| d.wifi && d.available)
                .take(4)
            {
                let scan = match self.commands.run(&words(&[
                    "--terse",
                    "--escape",
                    "yes",
                    "--fields",
                    "IN-USE,SSID,SIGNAL,SECURITY",
                    "device",
                    "wifi",
                    "list",
                    "ifname",
                    &device.interface,
                    "--rescan",
                    "auto",
                ])) {
                    Ok(scan) => scan,
                    Err(_) => {
                        snapshot.notice =
                            Some("Wi-Fi scan unavailable. Ethernet remains available.".into());
                        continue;
                    }
                };
                for line in scan.lines() {
                    let cols = fields(line);
                    if cols.len() != 4
                        || cols[1].is_empty()
                        || cols[1].len() > 32
                        || cols[1].chars().any(char::is_control)
                    {
                        continue;
                    }
                    let security = if cols[3].is_empty() || cols[3] == "--" {
                        Security::Open
                    } else if cols[3].contains("802.1X") || cols[3].contains("WEP") {
                        Security::Enterprise
                    } else if cols[3].contains("WPA3") && !cols[3].contains("WPA2") {
                        Security::Sae
                    } else {
                        Security::Personal
                    };
                    let ap = AccessPoint {
                        interface: device.interface.clone(),
                        ssid: cols[1].clone(),
                        signal: cols[2].parse::<u8>().unwrap_or(0).min(100),
                        security,
                        active: cols[0] == "*",
                    };
                    if let Some(old) = snapshot.access_points.iter_mut().find(|old| {
                        old.interface == ap.interface
                            && old.ssid == ap.ssid
                            && old.security == ap.security
                    }) {
                        old.signal = old.signal.max(ap.signal);
                        old.active |= ap.active;
                    } else {
                        snapshot.access_points.push(ap);
                    }
                }
            }
        }
        snapshot
            .access_points
            .sort_by(|a, b| b.signal.cmp(&a.signal).then_with(|| a.ssid.cmp(&b.ssid)));
        Ok(snapshot)
    }
    pub fn execute(&mut self, request: Request) -> Result<Update, String> {
        match request {
            Request::Refresh => Ok(Update {
                snapshot: self.snapshot()?,
                profile: None,
            }),
            Request::EnableWifi => {
                self.commands.run(&words(&["radio", "wifi", "on"]))?;
                Ok(Update {
                    snapshot: self.snapshot()?,
                    profile: None,
                })
            }
            Request::Connect(target, password) => {
                if !valid_interface(target.interface()) || password.chars().any(char::is_control) {
                    return Err("Invalid network settings.".into());
                }
                if let Target::Wifi { ssid, security, .. } = &target {
                    if ssid.is_empty()
                        || ssid.len() > 32
                        || ssid.chars().any(char::is_control)
                        || *security == Security::Enterprise
                    {
                        return Err("This Wi-Fi configuration is unsupported.".into());
                    }
                    if target.needs_password() && password.is_empty() {
                        return Err("Enter the Wi-Fi password.".into());
                    }
                }
                let uuid = std::fs::read_to_string("/proc/sys/kernel/random/uuid")
                    .map_err(|_| "Could not prepare the network connection.".to_string())?
                    .trim()
                    .to_string();
                if uuid.len() != 36 || !uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
                    return Err("Could not prepare the network connection.".into());
                }
                let profile = Profile::new(&target, &password, uuid.clone());
                let mut add = words(&[
                    "connection",
                    "add",
                    "type",
                    if matches!(target, Target::Wired(_)) {
                        "ethernet"
                    } else {
                        "wifi"
                    },
                    "ifname",
                    target.interface(),
                    "con-name",
                    &format!("Sankasi installer {uuid}"),
                    "connection.uuid",
                    &uuid,
                    "connection.autoconnect",
                    "yes",
                    "ipv4.method",
                    "auto",
                    "ipv6.method",
                    "auto",
                ]);
                if let Target::Wifi { ssid, security, .. } = &target {
                    add.extend(words(&["ssid", ssid]));
                    if target.needs_password() {
                        add.extend(words(&[
                            "wifi-sec.key-mgmt",
                            if *security == Security::Sae {
                                "sae"
                            } else {
                                "wpa-psk"
                            },
                            "wifi-sec.psk-flags",
                            "0",
                        ]));
                    }
                }
                self.commands.run(&add)?;
                let result = (|| {
                    let mut activate = words(&[
                        "connection",
                        "up",
                        "uuid",
                        &uuid,
                        "ifname",
                        target.interface(),
                    ]);
                    let mut secret = None;
                    if target.needs_password() {
                        let mut file = tempfile::NamedTempFile::new()
                            .map_err(|_| "Could not prepare Wi-Fi credentials.".to_string())?;
                        file.write_all(
                            format!("802-11-wireless-security.psk:{password}\n").as_bytes(),
                        )
                        .map_err(|_| "Could not prepare Wi-Fi credentials.".to_string())?;
                        activate.extend(words(&[
                            "passwd-file",
                            file.path()
                                .to_str()
                                .ok_or("Could not prepare Wi-Fi credentials.")?,
                        ]));
                        secret = Some(file);
                    }
                    self.commands.run(&activate)?;
                    drop(secret);
                    let snapshot = self.snapshot()?;
                    let active_uuid = self.commands.run(&words(&[
                        "--get-values",
                        "GENERAL.CON-UUID",
                        "device",
                        "show",
                        target.interface(),
                    ]))?;
                    if !snapshot
                        .devices
                        .iter()
                        .any(|d| d.interface == target.interface() && d.connected)
                        || active_uuid.trim() != uuid
                    {
                        return Err("Connection was not confirmed. Refresh and try again.".into());
                    }
                    Ok(Update {
                        snapshot,
                        profile: Some(profile),
                    })
                })();
                if result.is_err() {
                    let _ = self
                        .commands
                        .run(&words(&["connection", "delete", "uuid", &uuid]));
                }
                result
            }
        }
    }
}
fn valid_interface(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-.:".contains(c))
}
/// nmcli escapes colons/backslashes in terse fields; splitting on ':' corrupts SSIDs.
pub fn fields(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut escaped = false;
    for c in line.chars() {
        if escaped {
            fields.last_mut().unwrap().push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == ':' {
            fields.push(String::new());
        } else {
            fields.last_mut().unwrap().push(c);
        }
    }
    if escaped {
        return Vec::new();
    }
    fields
}

pub fn run(request: Request, dry_run: bool) -> Result<Update, String> {
    run_with(request, dry_run, SystemCommands)
}
fn run_with<C: Commands>(request: Request, dry_run: bool, commands: C) -> Result<Update, String> {
    if dry_run {
        // A dry run never invokes nmcli or changes the build/live host's network.
        let mut snapshot = Snapshot::preview();
        if let Request::Connect(target, password) = request {
            for device in &mut snapshot.devices {
                device.connected = device.interface == target.interface();
            }
            for ap in &mut snapshot.access_points {
                ap.active = matches!(&target,Target::Wifi{interface,ssid,..} if *interface==ap.interface&&*ssid==ap.ssid);
            }
            return Ok(Update {
                snapshot,
                profile: Some(Profile::new(
                    &target,
                    &password,
                    "00000000-0000-4000-8000-000000000001".into(),
                )),
            });
        }
        return Ok(Update {
            snapshot,
            profile: None,
        });
    }
    Backend { commands }.execute(request)
}


/// BL2458: check whether a default route exists (i.e. network connectivity for
/// package downloads). Reads /proc/net/route which lists kernel routing table
/// entries; a default route has destination 00000000. Returns true if found
/// within `timeout_ms` milliseconds, polling every 200 ms.
pub fn has_default_route(timeout_ms: u64) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms);
    loop {
        if let Ok(content) = std::fs::read_to_string("/proc/net/route") {
            // Each line after the header: Iface Destination Gateway Flags ...
            // A default route has Destination == "00000000"
            for line in content.lines().skip(1) {
                let fields: Vec<&str> = line.split_whitespace().collect();
                if fields.len() >= 2 && fields[1] == "00000000" {
                    return true;
                }
            }
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

#[cfg(test)]
#[path = "network_setup_tests.rs"]
mod bl1217_backend_tests;
