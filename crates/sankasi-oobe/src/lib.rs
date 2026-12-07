// ---------------------------------------------------------------------------
// BL3037: OOBE Wi-Fi screen — scan, sort, connect, spinner, skip
// ---------------------------------------------------------------------------

/// Connection status spinner pulse duration per look-and-feel.md §9 instant token (ms).
pub const SPINNER_PULSE_MS: u64 = 80;

/// Maximum time (seconds) to wait for a connection to complete.
pub const CONNECT_TIMEOUT_SECS: u64 = 5;

/// A discovered Wi-Fi access point.
#[derive(Clone, Debug)]
pub struct WifiNetwork {
    /// SSID (network name).
    pub ssid: String,
    /// Signal strength in dBm (higher = stronger, e.g. -30 is excellent, -90 is weak).
    pub signal_dbm: i32,
    /// Whether the network requires a password.
    pub secured: bool,
    /// BSSID (MAC address of the AP).
    pub bssid: String,
}

impl WifiNetwork {
    pub fn new(ssid: &str, signal_dbm: i32, secured: bool, bssid: &str) -> Self {
        Self {
            ssid: ssid.to_string(),
            signal_dbm,
            secured,
            bssid: bssid.to_string(),
        }
    }

    /// Human-readable signal quality label.
    pub fn signal_quality(&self) -> &'static str {
        if self.signal_dbm >= -50 {
            "Excellent"
        } else if self.signal_dbm >= -60 {
            "Good"
        } else if self.signal_dbm >= -70 {
            "Fair"
        } else {
            "Weak"
        }
    }
}

/// Sort networks by signal strength descending (strongest first).
pub fn sort_by_signal(networks: &mut [WifiNetwork]) {
    networks.sort_by_key(|a| std::cmp::Reverse(a.signal_dbm));
}

/// Connection state for the Wi-Fi screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionState {
    /// Not connected, showing network list.
    Disconnected,
    /// Password entry dialog open for a specific SSID.
    EnteringPassword { ssid: String },
    /// Connecting to a network (spinner active).
    Connecting { ssid: String, elapsed_ms: u64 },
    /// Successfully connected.
    Connected { ssid: String },
    /// Connection failed.
    Failed { ssid: String, reason: String },
    /// User skipped Wi-Fi setup (offline mode).
    Skipped,
}

/// Password visibility toggle state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasswordVisibility {
    Hidden,
    Visible,
}

impl PasswordVisibility {
    pub fn toggle(self) -> Self {
        match self {
            PasswordVisibility::Hidden => PasswordVisibility::Visible,
            PasswordVisibility::Visible => PasswordVisibility::Hidden,
        }
    }
}

/// The Wi-Fi screen state machine.
#[derive(Debug)]
pub struct WifiScreen {
    /// Discovered networks (sorted by signal strength).
    pub networks: Vec<WifiNetwork>,
    /// Current connection state.
    pub state: ConnectionState,
    /// Password being entered (cleared on state transition).
    pub password: String,
    /// Password visibility toggle.
    pub password_visibility: PasswordVisibility,
    /// Index of selected network in the list (for keyboard nav).
    pub selected_index: Option<usize>,
}

impl WifiScreen {
    pub fn new() -> Self {
        Self {
            networks: Vec::new(),
            state: ConnectionState::Disconnected,
            password: String::new(),
            password_visibility: PasswordVisibility::Hidden,
            selected_index: None,
        }
    }

    /// Load scanned networks and sort by signal strength.
    pub fn set_networks(&mut self, mut networks: Vec<WifiNetwork>) {
        sort_by_signal(&mut networks);
        self.networks = networks;
        self.selected_index = if self.networks.is_empty() {
            None
        } else {
            Some(0)
        };
    }

    /// Select a network by index.
    pub fn select(&mut self, index: usize) {
        if index < self.networks.len() {
            self.selected_index = Some(index);
        }
    }

    /// Begin connecting to the currently selected network.
    /// If the network is secured, transitions to EnteringPassword.
    /// If unsecured, transitions directly to Connecting.
    pub fn initiate_connect(&mut self) -> bool {
        let idx = match self.selected_index {
            Some(i) => i,
            None => return false,
        };
        let net = &self.networks[idx];
        if net.secured {
            self.state = ConnectionState::EnteringPassword {
                ssid: net.ssid.clone(),
            };
            self.password.clear();
            self.password_visibility = PasswordVisibility::Hidden;
        } else {
            self.state = ConnectionState::Connecting {
                ssid: net.ssid.clone(),
                elapsed_ms: 0,
            };
        }
        true
    }

    /// Submit the password and begin connecting.
    pub fn submit_password(&mut self) -> bool {
        match &self.state {
            ConnectionState::EnteringPassword { ssid } => {
                let ssid = ssid.clone();
                self.state = ConnectionState::Connecting {
                    ssid,
                    elapsed_ms: 0,
                };
                true
            }
            _ => false,
        }
    }

    /// Advance the connection timer. Returns true if still connecting.
    pub fn tick_connection(&mut self, delta_ms: u64) -> bool {
        match &mut self.state {
            ConnectionState::Connecting { elapsed_ms, .. } => {
                *elapsed_ms += delta_ms;
                if *elapsed_ms >= CONNECT_TIMEOUT_SECS * 1000 {
                    // Timeout — transition to failed.
                    let ssid = match &self.state {
                        ConnectionState::Connecting { ssid, .. } => ssid.clone(),
                        _ => unreachable!(),
                    };
                    self.state = ConnectionState::Failed {
                        ssid,
                        reason: "Connection timed out".to_string(),
                    };
                    false
                } else {
                    true
                }
            }
            _ => false,
        }
    }

    /// Mark the connection as successful (called when NM reports connected).
    pub fn mark_connected(&mut self) -> bool {
        match &self.state {
            ConnectionState::Connecting { ssid, .. } => {
                let ssid = ssid.clone();
                self.state = ConnectionState::Connected { ssid };
                self.password.clear();
                true
            }
            _ => false,
        }
    }

    /// Skip Wi-Fi setup entirely (offline mode).
    pub fn skip(&mut self) {
        self.state = ConnectionState::Skipped;
        self.password.clear();
    }

    /// Whether the desktop is reachable (connected or skipped).
    pub fn can_proceed(&self) -> bool {
        matches!(
            self.state,
            ConnectionState::Connected { .. } | ConnectionState::Skipped
        )
    }

    /// Whether the spinner should be visible.
    pub fn spinner_active(&self) -> bool {
        matches!(self.state, ConnectionState::Connecting { .. })
    }

    /// Spinner pulse progress (0.0 → 1.0) within the current pulse cycle.
    pub fn spinner_pulse_progress(&self) -> f64 {
        match &self.state {
            ConnectionState::Connecting { elapsed_ms, .. } => {
                let phase = (*elapsed_ms % SPINNER_PULSE_MS) as f64 / SPINNER_PULSE_MS as f64;
                phase.clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    /// Cancel password entry and return to the network list.
    pub fn cancel_password(&mut self) {
        if matches!(self.state, ConnectionState::EnteringPassword { .. }) {
            self.state = ConnectionState::Disconnected;
            self.password.clear();
        }
    }
}

impl Default for WifiScreen {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// BL3037 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3037_tests {
    use super::*;

    fn sample_networks() -> Vec<WifiNetwork> {
        vec![
            WifiNetwork::new("WeakNet", -85, true, "AA:BB:CC:DD:EE:01"),
            WifiNetwork::new("StrongNet", -35, true, "AA:BB:CC:DD:EE:02"),
            WifiNetwork::new("OpenCafe", -55, false, "AA:BB:CC:DD:EE:03"),
            WifiNetwork::new("MediumNet", -65, true, "AA:BB:CC:DD:EE:04"),
        ]
    }

    // -- Network sorting --------------------------------------------------

    #[test]
    fn bl3037_networks_sorted_by_signal_descending() {
        let mut nets = sample_networks();
        sort_by_signal(&mut nets);
        assert_eq!(nets[0].ssid, "StrongNet");
        assert_eq!(nets[1].ssid, "OpenCafe");
        assert_eq!(nets[2].ssid, "MediumNet");
        assert_eq!(nets[3].ssid, "WeakNet");
    }

    #[test]
    fn bl3037_set_networks_sorts_automatically() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        assert_eq!(screen.networks[0].ssid, "StrongNet");
        assert_eq!(screen.networks.len(), 4);
    }

    #[test]
    fn bl3037_empty_network_list() {
        let mut screen = WifiScreen::new();
        screen.set_networks(vec![]);
        assert!(screen.networks.is_empty());
        assert!(screen.selected_index.is_none());
    }

    // -- Signal quality labels --------------------------------------------

    #[test]
    fn bl3037_signal_quality_labels() {
        assert_eq!(WifiNetwork::new("X", -30, false, "").signal_quality(), "Excellent");
        assert_eq!(WifiNetwork::new("X", -55, false, "").signal_quality(), "Good");
        assert_eq!(WifiNetwork::new("X", -65, false, "").signal_quality(), "Fair");
        assert_eq!(WifiNetwork::new("X", -85, false, "").signal_quality(), "Weak");
    }

    // -- Connect flow: secured network ------------------------------------

    #[test]
    fn bl3037_secured_network_shows_password_field() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        screen.select(0); // StrongNet (secured)
        assert!(screen.initiate_connect());
        assert!(matches!(screen.state, ConnectionState::EnteringPassword { .. }));
    }

    #[test]
    fn bl3037_password_starts_hidden() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        screen.select(0);
        screen.initiate_connect();
        assert_eq!(screen.password_visibility, PasswordVisibility::Hidden);
    }

    #[test]
    fn bl3037_password_toggle_show_hide() {
        assert_eq!(PasswordVisibility::Hidden.toggle(), PasswordVisibility::Visible);
        assert_eq!(PasswordVisibility::Visible.toggle(), PasswordVisibility::Hidden);
    }

    #[test]
    fn bl3037_submit_password_starts_connecting() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        screen.select(0);
        screen.initiate_connect();
        screen.password = "correct-password".into();
        assert!(screen.submit_password());
        assert!(matches!(screen.state, ConnectionState::Connecting { .. }));
    }

    // -- Connect flow: open network ---------------------------------------

    #[test]
    fn bl3037_open_network_skips_password() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        // After sort: StrongNet(-35), OpenCafe(-55), MediumNet(-65), WeakNet(-85)
        screen.select(1); // OpenCafe (unsecured, index 1 after sort)
        assert!(screen.initiate_connect());
        assert!(matches!(screen.state, ConnectionState::Connecting { .. }));
    }

    // -- Connection success -----------------------------------------------

    #[test]
    fn bl3037_connect_success_within_timeout() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        screen.select(0);
        screen.initiate_connect();
        screen.password = "pass".into();
        screen.submit_password();
        // Simulate 2 seconds then mark connected.
        screen.tick_connection(2000);
        assert!(screen.spinner_active());
        screen.mark_connected();
        assert!(matches!(screen.state, ConnectionState::Connected { .. }));
        assert!(screen.can_proceed());
    }

    #[test]
    fn bl3037_connected_clears_password() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        screen.select(0);
        screen.initiate_connect();
        screen.password = "secret".into();
        screen.submit_password();
        screen.mark_connected();
        assert!(screen.password.is_empty(), "BL3037: password must be cleared after connect");
    }

    // -- Connection timeout -----------------------------------------------

    #[test]
    fn bl3037_connect_timeout_after_5_seconds() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        screen.select(0);
        screen.initiate_connect();
        screen.password = "wrong".into();
        screen.submit_password();
        // Tick past the 5-second timeout.
        for _ in 0..51 {
            screen.tick_connection(100);
        }
        assert!(
            matches!(screen.state, ConnectionState::Failed { .. }),
            "BL3037: must fail after 5 s timeout"
        );
    }

    // -- Spinner timing ---------------------------------------------------

    #[test]
    fn bl3037_spinner_pulse_is_80ms() {
        assert_eq!(SPINNER_PULSE_MS, 80, "BL3037: spinner must use instant token (80 ms)");
    }

    #[test]
    fn bl3037_spinner_active_during_connecting() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        screen.select(1); // OpenCafe (unsecured, index 1 after sort)
        screen.initiate_connect();
        assert!(screen.spinner_active());
    }

    #[test]
    fn bl3037_spinner_inactive_when_disconnected() {
        let screen = WifiScreen::new();
        assert!(!screen.spinner_active());
    }

    #[test]
    fn bl3037_spinner_pulse_progress_cycles() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        screen.select(1); // OpenCafe (unsecured, index 1 after sort)
        screen.initiate_connect();
        screen.tick_connection(40); // halfway through first pulse
        let p = screen.spinner_pulse_progress();
        assert!(p > 0.4 && p < 0.6, "BL3037: at 40 ms into 80 ms pulse, progress ~0.5, got {p}");
    }

    // -- Skip flow --------------------------------------------------------

    #[test]
    fn bl3037_skip_reaches_desktop_without_network() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        screen.skip();
        assert!(matches!(screen.state, ConnectionState::Skipped));
        assert!(screen.can_proceed(), "BL3037: skip must allow proceeding to desktop");
    }

    #[test]
    fn bl3037_skip_clears_password() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        screen.select(0);
        screen.initiate_connect();
        screen.password = "partial".into();
        screen.skip();
        assert!(screen.password.is_empty());
    }

    // -- Cancel password entry --------------------------------------------

    #[test]
    fn bl3037_cancel_password_returns_to_list() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        screen.select(0);
        screen.initiate_connect();
        screen.password = "oops".into();
        screen.cancel_password();
        assert!(matches!(screen.state, ConnectionState::Disconnected));
        assert!(screen.password.is_empty());
    }

    #[test]
    fn bl3037_cancel_only_works_in_entering_password_state() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        screen.select(1); // OpenCafe (unsecured, index 1 after sort)
        screen.initiate_connect(); // Connecting (open network)
        screen.cancel_password(); // should be no-op
        assert!(matches!(screen.state, ConnectionState::Connecting { .. }));
    }

    // -- Selection --------------------------------------------------------

    #[test]
    fn bl3037_select_clamps_to_valid_range() {
        let mut screen = WifiScreen::new();
        screen.set_networks(sample_networks());
        screen.select(999); // out of range
        assert_eq!(screen.selected_index, Some(0), "BL3037: invalid index must not change selection");
    }

    #[test]
    fn bl3037_initiate_connect_without_selection_fails() {
        let mut screen = WifiScreen::new();
        screen.set_networks(vec![]);
        assert!(!screen.initiate_connect());
    }

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3037_connect_timeout_is_5_seconds() {
        assert_eq!(CONNECT_TIMEOUT_SECS, 5, "BL3037: connect must complete within 5 s");
    }
}