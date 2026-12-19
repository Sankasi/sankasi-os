//! Backend trait abstractions for the welcome wizard steps.
//!
//! Each wizard step connects to a real system service via a trait, with
//! a fake implementation for headless testing. Real backends use D-Bus
//! or shell commands; fakes record calls and return canned responses.

// ---------------------------------------------------------------------------
// Keyboard layout backend
// ---------------------------------------------------------------------------

/// Trait for setting the system keyboard layout.
pub trait KeyboardBackend {
 /// Set the active keyboard layout (e.g., "us", "de", "fr").
 fn set_layout(&self, layout: &str) -> Result<(), String>;
}

/// Real keyboard backend using `localectl` or writing to `/etc/default/keyboard`.
pub struct RealKeyboardBackend;

impl KeyboardBackend for RealKeyboardBackend {
 fn set_layout(&self, layout: &str) -> Result<(), String> {
 // Try localectl first (systemd).
 let mut cmd = std::process::Command::new("localectl");
 cmd.args(["set-x11-keymap", layout]);
 match cmd.output() {
 Ok(out) if out.status.success() => Ok(()),
 _ => {
 // Fallback: write to /etc/default/keyboard (Debian-style).
 let content = format!(
 "XKBMODEL=\"pc105\"\nXKBLAYOUT=\"{}\"\nXKBVARIANT=\"\"\nXKBOPTIONS=\"\"\n",
 layout
 );
 std::fs::write("/etc/default/keyboard", content)
 .map_err(|e| format!("Failed to write keyboard config: {}", e))
 }
 }
 }
}

/// Fake keyboard backend for testing — records the last layout set.
#[derive(Default)]
pub struct FakeKeyboardBackend {
 pub last_layout: std::sync::Mutex<Option<String>>,
}

impl KeyboardBackend for FakeKeyboardBackend {
 fn set_layout(&self, layout: &str) -> Result<(), String> {
 *self.last_layout.lock().unwrap() = Some(layout.to_string());
 Ok(())
 }
}

// ---------------------------------------------------------------------------
// Wi-Fi backend
// ---------------------------------------------------------------------------

/// A discovered Wi-Fi network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiNetwork {
 pub ssid: String,
 pub signal_strength: u8,
 pub secured: bool,
}

/// Trait for Wi-Fi operations via NetworkManager.
pub trait WifiBackend {
 /// Scan and list available networks.
 fn scan_networks(&self) -> Result<Vec<WifiNetwork>, String>;
 /// Connect to a network (with optional password for secured networks).
 fn connect(&self, ssid: &str, password: Option<&str>) -> Result<(), String>;
 /// BL3037: true once an active connection has an IPv4 address.
 fn has_ipv4(&self) -> bool;
}

/// Real Wi-Fi backend using NetworkManager D-Bus API.
pub struct RealWifiBackend;

impl WifiBackend for RealWifiBackend {
 fn has_ipv4(&self) -> bool {
 crate::WelcomeState::has_ipv4_address()
 }

 fn scan_networks(&self) -> Result<Vec<WifiNetwork>, String> {
 // Use nmcli to scan and list networks.
 let output = std::process::Command::new("nmcli")
 .args(["-t", "-f", "SSID,SIGNAL,SECURITY", "dev", "wifi", "list"])
 .output()
 .map_err(|e| format!("nmcli failed: {}", e))?;
 let stdout = String::from_utf8_lossy(&output.stdout);
 let mut networks = Vec::new();
 for line in stdout.lines() {
 let parts: Vec<&str> = line.split(':').collect();
 if parts.len() >= 3 && !parts[0].is_empty() {
 let signal = parts[1].parse::<u8>().unwrap_or(0);
 networks.push(WifiNetwork {
 ssid: parts[0].to_string(),
 signal_strength: signal,
 secured: !parts[2].is_empty() && parts[2] != "--",
 });
 }
 }
 Ok(networks)
 }

 fn connect(&self, ssid: &str, password: Option<&str>) -> Result<(), String> {
 let mut cmd = std::process::Command::new("nmcli");
 cmd.args(["dev", "wifi", "connect", ssid]);
 if let Some(pw) = password {
 cmd.args(["password", pw]);
 }
 let output = cmd
 .output()
 .map_err(|e| format!("nmcli connect failed: {}", e))?;
 if output.status.success() {
 Ok(())
 } else {
 Err(format!(
 "Connection failed: {}",
 String::from_utf8_lossy(&output.stderr)
 ))
 }
 }
}

/// Fake Wi-Fi backend for testing — returns canned networks and records connections.
#[derive(Default)]
pub struct FakeWifiBackend {
 pub connected_ssid: std::sync::Mutex<Option<String>>,
 pub scan_result: std::sync::Mutex<Option<Vec<WifiNetwork>>>,
 /// BL3037: the password the last connect was given.
 pub last_password: std::sync::Mutex<Option<String>>,
}

impl FakeWifiBackend {
 pub fn new() -> Self {
 Self {
 connected_ssid: std::sync::Mutex::new(None),
 last_password: std::sync::Mutex::new(None),
 scan_result: std::sync::Mutex::new(Some(vec![
 WifiNetwork { ssid: "HomeNetwork".into(), signal_strength: 85, secured: true },
 WifiNetwork { ssid: "GuestWiFi".into(), signal_strength: 62, secured: false },
 WifiNetwork { ssid: "Office5G".into(), signal_strength: 45, secured: true },
 ])),
 }
 }
}

impl WifiBackend for FakeWifiBackend {
 fn has_ipv4(&self) -> bool {
 self.connected_ssid.lock().unwrap().is_some()
 }

 fn scan_networks(&self) -> Result<Vec<WifiNetwork>, String> {
 self.scan_result
 .lock()
 .unwrap()
 .clone()
 .ok_or_else(|| "No scan result configured".into())
 }

  fn connect(&self, ssid: &str, password: Option<&str>) -> Result<(), String> {
 *self.last_password.lock().unwrap() = password.map(|p| p.to_string());
 *self.connected_ssid.lock().unwrap() = Some(ssid.to_string());
 Ok(())
 }
}

// ---------------------------------------------------------------------------
// User account backend
// ---------------------------------------------------------------------------

/// Trait for creating user accounts via accountsservice or useradd.
pub trait AccountBackend {
 /// Create a new user with the given username and full name.
 fn create_user(&self, username: &str, full_name: &str) -> Result<(), String>;
 /// Check if a user already exists.
 fn user_exists(&self, username: &str) -> bool;
}

/// Real account backend using `useradd` and accountsservice D-Bus.
pub struct RealAccountBackend;

impl AccountBackend for RealAccountBackend {
 fn create_user(&self, username: &str, full_name: &str) -> Result<(), String> {
 // First check if user exists.
 if self.user_exists(username) {
 return Err(format!("User '{}' already exists", username));
 }
 // Create user with home directory. BL10085 (owner, 17 Dec): the login shell
 // is zsh — the shell sankasi-core depends on and the owner confirmed — with
 // /bin/bash as the fallback on an image built without it.
 let shell = if std::path::Path::new("/usr/bin/zsh").is_file() { "/usr/bin/zsh" } else { "/bin/bash" };
 let output = std::process::Command::new("useradd")
 .args(["-m", "-c", full_name, "-s", shell, username])
 .output()
 .map_err(|e| format!("useradd failed: {}", e))?;
 if output.status.success() {
 Ok(())
 } else {
 Err(format!(
 "useradd failed: {}",
 String::from_utf8_lossy(&output.stderr)
 ))
 }
 }

 fn user_exists(&self, username: &str) -> bool {
 std::process::Command::new("getent")
 .args(["passwd", username])
 .output()
 .map(|o| o.status.success())
 .unwrap_or(false)
 }
}

/// Fake account backend for testing — tracks created users.
#[derive(Default)]
pub struct FakeAccountBackend {
 pub users: std::sync::Mutex<std::collections::HashSet<String>>,
}

impl AccountBackend for FakeAccountBackend {
 fn create_user(&self, username: &str, _full_name: &str) -> Result<(), String> {
 let mut users = self.users.lock().unwrap();
 if users.contains(username) {
 Err(format!("User '{}' already exists", username))
 } else {
 users.insert(username.to_string());
 Ok(())
 }
 }

 fn user_exists(&self, username: &str) -> bool {
 self.users.lock().unwrap().contains(username)
 }
}

// ---------------------------------------------------------------------------
// Appearance backend
// ---------------------------------------------------------------------------

/// Trait for setting the system-wide appearance theme.
pub trait AppearanceBackend {
 /// Set the theme to dark or light.
 fn set_theme(&self, dark: bool) -> Result<(), String>;
}

/// Real appearance backend writing to GSettings/dconf or a config file.
pub struct RealAppearanceBackend;

impl AppearanceBackend for RealAppearanceBackend {
 fn set_theme(&self, dark: bool) -> Result<(), String> {
 // Write to sankasi config file.
 let theme_name = if dark { "dark" } else { "light" };
 let config_dir = if let Ok(home) = std::env::var("HOME") {
 format!("{}/.config/sankasi", home)
 } else {
 "/tmp/sankasi-config".into()
 };
 std::fs::create_dir_all(&config_dir).map_err(|e| format!("mkdir failed: {}", e))?;
 let content = format!("[appearance]\ntheme={}\n", theme_name);
 std::fs::write(format!("{}/settings.ini", config_dir), content)
 .map_err(|e| format!("write failed: {}", e))
 }
}

/// Fake appearance backend for testing — records the last theme set.
#[derive(Default)]
pub struct FakeAppearanceBackend {
 pub last_dark: std::sync::Mutex<Option<bool>>,
}

impl AppearanceBackend for FakeAppearanceBackend {
 fn set_theme(&self, dark: bool) -> Result<(), String> {
 *self.last_dark.lock().unwrap() = Some(dark);
 Ok(())
 }
}