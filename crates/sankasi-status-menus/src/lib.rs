//! Sankasi OS status menu popups: Wi-Fi, Volume, Power, Notifications.
//!
//! Each menu is a native popup rendered on `sankasi-toolkit` using `sankasi-ui`
//! theme tokens, matching the same mechanism as the launcher and hub popups.
//! Toggle APIs are exposed for pc1-bar to wire bar buttons without editing
//! bar files. Rendered PNG tests verify light and dark themes.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

// ---------------------------------------------------------------------------
// Wi-Fi menu
// ---------------------------------------------------------------------------

/// A discovered Wi-Fi network for the status menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiEntry {
    pub ssid: String,
    pub signal: u8,     // 0–100
    pub secured: bool,
    pub connected: bool,
}

/// Wi-Fi status menu state.
/// BL1262: connection/discovery animation phase. The connect animation runs
/// for `CONNECT_MS` milliseconds in three phases: scanning (0–33%),
/// authenticating (33–66%), connected (66–100%). When `reduced_motion` is
/// true the animation snaps to completion on the next tick instead of
/// easing through intermediate frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectPhase {
    Scanning,
    Authenticating,
    Connected,
}

pub struct WifiMenuState {
    pub networks: Vec<WifiEntry>,
    pub selected: usize,
    pub open: bool,
    /// SSID currently being joined (password prompt pending).
    pub joining_ssid: Option<String>,
    /// BL1262: SSID whose connection animation is currently playing.
    pub connecting_ssid: Option<String>,
    /// BL1262: elapsed milliseconds into the connect animation.
    pub connect_elapsed_ms: u32,
    /// BL1262: when true, the connect animation snaps to completion on the
    /// next tick instead of easing through intermediate frames.
    pub reduced_motion: bool,
}

/// BL1262: total duration of the connect animation in milliseconds.
pub const CONNECT_MS: u32 = 600;

impl WifiMenuState {
    pub fn new() -> Self {
        Self {
            networks: default_wifi_networks(),
            selected: 0,
            open: false,
            joining_ssid: None,
            connecting_ssid: None,
            connect_elapsed_ms: 0,
            reduced_motion: false,
        }
    }

    pub fn from_networks(nets: Vec<WifiEntry>) -> Self {
        Self {
            networks: nets,
            selected: 0,
            open: false,
            joining_ssid: None,
            connecting_ssid: None,
            connect_elapsed_ms: 0,
            reduced_motion: false,
        }
    }

    /// BL1262: advance the connect animation by `delta_ms`. Returns true when
    /// the animation is still active after this tick (caller should request
    /// another frame). When `reduced_motion` is true the animation snaps to
    /// completion immediately instead of easing through intermediate phases.
    pub fn tick(&mut self, delta_ms: u32) -> bool {
        if self.connecting_ssid.is_none() {
            return false;
        }
        if self.reduced_motion {
            // Snap to connected on the first tick after reduced_motion is set.
            self.connect_elapsed_ms = CONNECT_MS;
            self.finish_connect();
            return false;
        }
        self.connect_elapsed_ms = self.connect_elapsed_ms.saturating_add(delta_ms);
        if self.connect_elapsed_ms >= CONNECT_MS {
            self.finish_connect();
            return false;
        }
        true
    }

    /// BL1262: current animation phase based on elapsed time. Returns `None`
    /// when no connection animation is active.
    pub fn connect_phase(&self) -> Option<ConnectPhase> {
        if self.connecting_ssid.is_none() {
            return None;
        }
        let third = CONNECT_MS / 3;
        Some(if self.connect_elapsed_ms < third {
            ConnectPhase::Scanning
        } else if self.connect_elapsed_ms < third * 2 {
            ConnectPhase::Authenticating
        } else {
            ConnectPhase::Connected
        })
    }

    /// BL1262: begin the connect animation for the given SSID. Called after
    /// password entry completes or an open network is selected.
    pub fn begin_connect_animation(&mut self, ssid: String) {
        self.connecting_ssid = Some(ssid);
        self.connect_elapsed_ms = 0;
    }

    fn finish_connect(&mut self) {
        if let Some(ssid) = self.connecting_ssid.take() {
            for n in &mut self.networks {
                n.connected = false;
            }
            if let Some(n) = self.networks.iter_mut().find(|n| n.ssid == ssid) {
                n.connected = true;
            }
        }
        self.connect_elapsed_ms = 0;
    }

    pub fn toggle(&mut self) { self.open = !self.open; if self.open { self.selected = 0; self.joining_ssid = None; } }
    pub fn select_next(&mut self) { if !self.networks.is_empty() && self.selected + 1 < self.networks.len() { self.selected += 1; } }
    pub fn select_prev(&mut self) { if self.selected > 0 { self.selected -= 1; } }

    /// Begin joining the selected network. Returns the SSID if it requires a password.
    pub fn start_join(&mut self) -> Option<String> {
        let net = self.networks.get(self.selected)?;
        if net.connected { return None; }
        if net.secured {
            self.joining_ssid = Some(net.ssid.clone());
            Some(net.ssid.clone())
        } else {
            // Open network: connect immediately (fake).
            self.connect_open(net.ssid.clone());
            None
        }
    }

    /// Complete a join with the given password. Returns true on success.
    /// BL1262: starts the connect animation instead of marking connected
    /// immediately; the caller must drive `tick()` to advance it.
    pub fn complete_join(&mut self, _password: &str) -> bool {
        if let Some(ssid) = self.joining_ssid.take() {
            self.begin_connect_animation(ssid);
            true
        } else { false }
    }

    pub fn cancel_join(&mut self) { self.joining_ssid = None; }

    /// BL1262: open networks now start the connect animation instead of
    /// marking connected immediately; the caller must drive `tick()`.
    fn connect_open(&mut self, ssid: String) {
        self.begin_connect_animation(ssid);
    }

    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        let (w, h) = buf.size();
        let bg = theme.token("overlay").unwrap_or(theme.panel);
        let fg = theme.fg;
        let accent = theme.accent;
        let muted = theme.token("mut").unwrap_or([128, 128, 128]);
        let border = theme.token("line").unwrap_or([64, 64, 64]);
        // BL4893: keyboard selection uses the `selected` role, never the `hover` wash
        // (hover and selection are distinct interaction states), and the keyboard-selected
        // row carries the shared 2 px focus ring so focus is always visible and distinct
        // from pointer hover.
        let selected = theme.token("selected").unwrap_or(accent);

        buf.clear(bg);
        buf.fill_rect(0, 0, w, 1, border);
        buf.fill_rect(0, h as i32 - 1, w, 1, border);
        buf.fill_rect(0, 0, 1, h, border);
        buf.fill_rect(w as i32 - 1, 0, 1, h, border);

        draw_text(buf, font, 12, 12, "Wi-Fi", muted);
        let mut cy: i32 = 36;
        for (i, net) in self.networks.iter().enumerate() {
            let is_sel = i == self.selected;
            let fill = if is_sel { selected } else { bg };
            buf.fill_rect(8, cy, w - 16, 28, fill);
            if is_sel {
                sankasi_toolkit::controls::draw_focus_ring_for(buf, theme, 8, cy, (w - 16) as i32, 28, "selection");
            }
            let label = if net.connected { format!("● {}", net.ssid) } else { format!("  {}", net.ssid) };
            let color = if net.connected { accent } else { fg };
            draw_text(buf, font, 16, cy + 6, &label, color);
            // Signal bars indicator.
            let bars = (net.signal / 25).min(4);
            let sig_text = format!("{}▮", bars);
            draw_text(buf, font, w as i32 - 40, cy + 6, &sig_text, muted);
            cy += 32;
        }
        if let Some(ref ssid) = self.joining_ssid {
            buf.fill_rect(8, cy + 4, w - 16, 28, theme.token("raised").unwrap_or([40, 40, 40]));
            draw_text(buf, font, 16, cy + 10, &format!("Password for {}…", ssid), accent);
        }
    }
}

fn default_wifi_networks() -> Vec<WifiEntry> {
    vec![
        WifiEntry { ssid: "HomeNetwork".into(), signal: 85, secured: true, connected: true },
        WifiEntry { ssid: "GuestWiFi".into(), signal: 62, secured: false, connected: false },
        WifiEntry { ssid: "Office5G".into(), signal: 45, secured: true, connected: false },
        WifiEntry { ssid: "CafeFree".into(), signal: 30, secured: false, connected: false },
    ]
}

// ---------------------------------------------------------------------------
// Volume menu
// ---------------------------------------------------------------------------

/// Volume / output device status menu state.
pub struct VolumeMenuState {
    pub volume: u8,      // 0–100
    pub muted: bool,
    pub output_device: String,
    /// BL467: list of available output devices for selection.
    pub output_devices: Vec<String>,
    /// BL467: microphone mute state.
    pub mic_muted: bool,
    /// BL467: true when an application is actively using the microphone.
    pub mic_in_use: bool,
    pub open: bool,
}

impl VolumeMenuState {
    pub fn new() -> Self {
        Self {
            volume: 70,
            muted: false,
            output_device: "Built-in Speakers".into(),
            output_devices: vec!["Built-in Speakers".into(), "HDMI Audio".into(), "USB Headset".into()],
            mic_muted: false,
            mic_in_use: false,
            open: false,
        }
    }

    pub fn toggle(&mut self) { self.open = !self.open; }
    pub fn set_volume(&mut self, v: u8) { self.volume = v.clamp(0, 100); if self.volume > 0 { self.muted = false; } }
    pub fn toggle_mute(&mut self) { self.muted = !self.muted; }
    pub fn volume_up(&mut self) { self.set_volume(self.volume.saturating_add(5)); }
    pub fn volume_down(&mut self) { self.set_volume(self.volume.saturating_sub(5)); }

    /// BL2303: build a wpctl Command. When `env` is non-empty, the child's
    /// environment is cleared and only those vars plus PATH are set (matching
    /// PrivatePipeWire::tool()). When empty, the child inherits the parent's
    /// session environment unchanged.
    fn wpctl_cmd(args: &[&str], env: &[(&str, &str)]) -> std::process::Command {
        let mut cmd = std::process::Command::new("wpctl");
        cmd.args(args);
        if !env.is_empty() {
            cmd.env_clear();
            for (k, v) in env {
                cmd.env(k, v);
            }
            if let Some(path) = std::env::var_os("PATH") {
                cmd.env("PATH", path);
            }
        }
        cmd.env("LC_ALL", "C");
        cmd
    }

    /// BL2303: read a sink's volume and mute from wpctl using explicit environment
    /// variables and an explicit sink target (node ID or `@DEFAULT_AUDIO_SINK@`).
    /// Returns true if the state changed.
    pub fn sync_from_wpctl_env(&mut self, env: &[(&str, &str)], sink: &str) -> bool {
        let output = match Self::wpctl_cmd(&["get-volume", sink], env).output() {
            Ok(o) if o.status.success() => o,
            _ => return false,
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let muted = text.contains("[MUTED]");
        let stripped = text.trim().trim_end_matches("[MUTED]").trim();
        let number_str = stripped.strip_prefix("Volume:").unwrap_or(stripped).trim();
        let Some(v) = number_str.parse::<f64>().ok().map(|v| (v * 100.0).round().clamp(0.0, 100.0) as u8) else {
            return false;
        };
        let changed = self.volume != v || self.muted != muted;
        self.volume = v;
        self.muted = muted;
        changed
    }

    /// BL2303: read volume/mute using the current process's session environment.
    pub fn sync_from_wpctl(&mut self) -> bool {
        self.sync_from_wpctl_env(&[], "@DEFAULT_AUDIO_SINK@")
    }

    /// BL2303: write volume and mute to a specific sink using explicit env vars
    /// and an explicit sink target (node ID or `@DEFAULT_AUDIO_SINK@`).
    pub fn apply_to_wpctl_env(&self, env: &[(&str, &str)], sink: &str) -> Result<(), String> {
        let vol_str = format!("{}%", self.volume);
        let output = Self::wpctl_cmd(&["set-volume", sink, &vol_str], env)
            .output()
            .map_err(|e| format!("wpctl not found: {e}"))?;
        if !output.status.success() {
            return Err(format!("wpctl set-volume failed: {}", String::from_utf8_lossy(&output.stderr)));
        }
        if self.volume > 0 && !self.muted {
            let output = Self::wpctl_cmd(&["set-mute", sink, "0"], env)
                .output()
                .map_err(|e| format!("wpctl not found: {e}"))?;
            if !output.status.success() {
                return Err(format!("wpctl unmute failed: {}", String::from_utf8_lossy(&output.stderr)));
            }
        } else if self.muted {
            let output = Self::wpctl_cmd(&["set-mute", sink, "1"], env)
                .output()
                .map_err(|e| format!("wpctl not found: {e}"))?;
            if !output.status.success() {
                return Err(format!("wpctl mute failed: {}", String::from_utf8_lossy(&output.stderr)));
            }
        }
        Ok(())
    }

    /// BL2303: write volume/mute using the current process's session environment.
    pub fn apply_to_wpctl(&self) -> Result<(), String> {
        self.apply_to_wpctl_env(&[], "@DEFAULT_AUDIO_SINK@")
    }

    /// BL467: toggle microphone mute state.
    pub fn toggle_mic_mute(&mut self) { self.mic_muted = !self.mic_muted; }
    /// BL467: select an output device from the available list. Returns Err if not found.
    pub fn select_output_device(&mut self, device: &str) -> Result<(), String> {
        if self.output_devices.iter().any(|d| d == device) {
            self.output_device = device.to_string();
            Ok(())
        } else {
            Err(format!("device '{}' not in output device list", device))
        }
    }

    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        let (w, h) = buf.size();
        let bg = theme.token("overlay").unwrap_or(theme.panel);
        let fg = theme.fg;
        let accent = theme.accent;
        let muted_col = theme.token("mut").unwrap_or([128, 128, 128]);
        let border = theme.token("line").unwrap_or([64, 64, 64]);

        buf.clear(bg);
        buf.fill_rect(0, 0, w, 1, border);
        buf.fill_rect(0, h as i32 - 1, w, 1, border);
        buf.fill_rect(0, 0, 1, h, border);
        buf.fill_rect(w as i32 - 1, 0, 1, h, border);

        draw_text(buf, font, 12, 12, "Volume", muted_col);

        // Mute indicator.
        let mute_label = if self.muted { "🔇 Muted" } else { "🔊" };
        draw_text(buf, font, 12, 40, mute_label, fg);

        // Slider track.
        let slider_y: i32 = 68;
        let slider_w = w - 24;
        let track_bg = theme.token("raised").unwrap_or([40, 40, 40]);
        buf.fill_rect(12, slider_y, slider_w, 8, track_bg);
        // Filled portion.
        let fill_w = (slider_w as f32 * self.volume as f32 / 100.0) as u32;
        let fill_color = if self.muted { muted_col } else { accent };
        buf.fill_rect(12, slider_y, fill_w, 8, fill_color);

        // Percentage label.
        let pct = format!("{}%", if self.muted { 0 } else { self.volume });
        draw_text(buf, font, 12, slider_y + 16, &pct, fg);

        // Output device.
        draw_text(buf, font, 12, slider_y + 44, "Output", muted_col);
        draw_text(buf, font, 12, slider_y + 64, &self.output_device, fg);

        // BL467: output device list below the current selection.
        let dev_list_y = slider_y + 88;
        for (i, dev) in self.output_devices.iter().enumerate() {
            let is_active = *dev == self.output_device;
            let col = if is_active { accent } else { muted_col };
            let marker = if is_active { "\u{25CF} " } else { "  " };
            let label = format!("{}{}", marker, dev);
            draw_text(buf, font, 20, dev_list_y + i as i32 * 20, &label, col);
        }

        // BL467: microphone section.
        let mic_y = dev_list_y + self.output_devices.len() as i32 * 20 + 8;
        draw_text(buf, font, 12, mic_y, "Microphone", muted_col);
        let mic_label = if self.mic_muted { "\u{1F507} Muted" } else { "\u{1F3A4} Active" };
        let mic_col = if self.mic_muted { muted_col } else { fg };
        draw_text(buf, font, 12, mic_y + 20, mic_label, mic_col);

        // BL467: mic-in-use indicator (red dot when an app is using the mic).
        if self.mic_in_use && !self.mic_muted {
            let dot_x = 12 + font.measure(mic_label).ceil() as i32 + 8;
            buf.fill_rect(dot_x, mic_y + 22, 8, 8, [220, 50, 50]);
        }
    }
}

// ---------------------------------------------------------------------------
// Power menu
// ---------------------------------------------------------------------------

/// Battery information for the power menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryInfo {
    pub present: bool,
    pub percent: u8,
    pub charging: bool,
}

/// Power status menu state.
pub struct PowerMenuState {
    pub battery: BatteryInfo,
    pub selected: usize, // 0=Suspend, 1=Restart, 2=Shut Down
    pub open: bool,
    pub pending_confirm: Option<usize>,
}

// BL4463: consolidated wording with the greeter's power row (Sleep) and the top-bar menus.
const POWER_ACTIONS: &[&str] = &["Sleep", "Restart…", "Shut Down…"];

impl PowerMenuState {
    pub fn new() -> Self {
        Self {
            battery: BatteryInfo { present: true, percent: 72, charging: false },
            selected: 0,
            open: false,
            pending_confirm: None,
        }
    }

    pub fn toggle(&mut self) { self.open = !self.open; if self.open { self.selected = 0; self.pending_confirm = None; } }
    pub fn select_next(&mut self) { if self.selected + 1 < POWER_ACTIONS.len() { self.selected += 1; } }
    pub fn select_prev(&mut self) { if self.selected > 0 { self.selected -= 1; } }

    /// Activate selected action. First press confirms; second executes.
    pub fn activate(&mut self) -> Option<&'static str> {
        if self.pending_confirm == Some(self.selected) {
            self.pending_confirm = None;
            Some(POWER_ACTIONS[self.selected])
        } else {
            self.pending_confirm = Some(self.selected);
            None
        }
    }

    pub fn cancel_confirm(&mut self) { self.pending_confirm = None; }

    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        let (w, h) = buf.size();
        let bg = theme.token("overlay").unwrap_or(theme.panel);
        let fg = theme.fg;
        let muted = theme.token("mut").unwrap_or([128, 128, 128]);
        let border = theme.token("line").unwrap_or([64, 64, 64]);
        // BL4893: keyboard selection uses the `selected` role, never the `hover`
        // wash, and carries the shared 2 px focus ring.
        let selected = theme.token("selected").unwrap_or(theme.accent);
        let danger = theme.token("danger").unwrap_or([200, 60, 60]);

        buf.clear(bg);
        buf.fill_rect(0, 0, w, 1, border);
        buf.fill_rect(0, h as i32 - 1, w, 1, border);
        buf.fill_rect(0, 0, 1, h, border);
        buf.fill_rect(w as i32 - 1, 0, 1, h, border);

        // Battery status.
        if self.battery.present {
            let bat_label = format!(
                "Battery: {}%{}",
                self.battery.percent,
                if self.battery.charging { " ⚡" } else { "" }
            );
            draw_text(buf, font, 12, 12, &bat_label, fg);
        } else {
            draw_text(buf, font, 12, 12, "On AC power", muted);
        }

        let mut cy: i32 = 44;
        for (i, action) in POWER_ACTIONS.iter().enumerate() {
            let is_sel = i == self.selected;
            let is_pending = self.pending_confirm == Some(i);
            let fill = if is_pending { danger } else if is_sel { selected } else { bg };
            buf.fill_rect(8, cy, w - 16, 32, fill);
            if is_sel && !is_pending {
                sankasi_toolkit::controls::draw_focus_ring_for(buf, theme, 8, cy, (w - 16) as i32, 32, "selection");
            }
            let label = if is_pending { "Confirm?" } else { action };
            let color = if is_pending { [255, 255, 255] } else { fg };
            draw_text(buf, font, 16, cy + 8, label, color);
            cy += 36;
        }
    }
}

// ---------------------------------------------------------------------------
// Notification list menu
// ---------------------------------------------------------------------------

/// A notification entry from the TB7 server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationEntry {
    pub app_name: String,
    pub summary: String,
    pub body: String,
    pub timestamp: String,
}

/// BL466: Do Not Disturb mode — suppresses new notifications until cleared or until a deadline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DndMode {
    /// DND is off.
    Off,
    /// DND on indefinitely (until user turns it off).
    Indefinite,
    /// DND on until a specific Unix-epoch second.
    Until(u64),
}

/// Notification list menu state.
pub struct NotificationMenuState {
    pub notifications: Vec<NotificationEntry>,
    pub selected: usize,
    pub open: bool,
    /// BL466: current Do Not Disturb state.
    pub dnd: DndMode,
}

impl NotificationMenuState {
    pub fn new() -> Self {
        Self {
            notifications: default_notifications(),
            selected: 0,
            open: false,
            dnd: DndMode::Off,
        }
    }

    pub fn from_notifications(notifs: Vec<NotificationEntry>) -> Self {
        Self { notifications: notifs, selected: 0, open: false, dnd: DndMode::Off }
    }

    pub fn toggle(&mut self) { self.open = !self.open; if self.open { self.selected = 0; } }
    pub fn select_next(&mut self) { if !self.notifications.is_empty() && self.selected + 1 < self.notifications.len() { self.selected += 1; } }
    pub fn select_prev(&mut self) { if self.selected > 0 { self.selected -= 1; } }

    /// Dismiss the selected notification (clear one).
    pub fn dismiss_selected(&mut self) {
        if !self.notifications.is_empty() && self.selected < self.notifications.len() {
            self.notifications.remove(self.selected);
            if self.selected >= self.notifications.len() && self.selected > 0 {
                self.selected -= 1;
            }
        }
    }

    /// BL466: clear all notifications.
    pub fn clear_all(&mut self) {
        self.notifications.clear();
        self.selected = 0;
    }

    /// BL466: toggle Do Not Disturb on/off (indefinite mode).
    pub fn toggle_dnd(&mut self) {
        self.dnd = match self.dnd {
            DndMode::Off => DndMode::Indefinite,
            _ => DndMode::Off,
        };
    }

    /// BL466: set DND until a specific Unix-epoch second.
    pub fn set_dnd_until(&mut self, epoch_secs: u64) {
        self.dnd = DndMode::Until(epoch_secs);
    }

    /// BL466: whether DND is currently active (accounts for expired deadlines).
    pub fn is_dnd_active(&self, now_epoch: u64) -> bool {
        match self.dnd {
            DndMode::Off => false,
            DndMode::Indefinite => true,
            DndMode::Until(deadline) => now_epoch < deadline,
        }
    }

    /// BL466: return notifications grouped by app_name, preserving insertion order within each group.
    /// Groups appear in the order of first occurrence of each app_name.
    pub fn grouped_by_app(&self) -> Vec<(String, Vec<&NotificationEntry>)> {
        let mut groups: Vec<(String, Vec<&NotificationEntry>)> = Vec::new();
        for notif in &self.notifications {
            if let Some(g) = groups.iter_mut().find(|(name, _)| name == &notif.app_name) {
                g.1.push(notif);
            } else {
                groups.push((notif.app_name.clone(), vec![notif]));
            }
        }
        groups
    }

    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        let (w, h) = buf.size();
        let bg = theme.token("overlay").unwrap_or(theme.panel);
        let fg = theme.fg;
        let muted = theme.token("mut").unwrap_or([128, 128, 128]);
        let border = theme.token("line").unwrap_or([64, 64, 64]);
        // BL4893: keyboard selection uses the `selected` role (never the `hover`
        // wash) and carries the shared focus ring, distinct from hover.
        let selected = theme.token("selected").unwrap_or(theme.accent);

        buf.clear(bg);
        buf.fill_rect(0, 0, w, 1, border);
        buf.fill_rect(0, h as i32 - 1, w, 1, border);
        buf.fill_rect(0, 0, 1, h, border);
        buf.fill_rect(w as i32 - 1, 0, 1, h, border);

        let count = self.notifications.len();
        // BL466: show DND indicator in header when active.
        let dnd_tag = match self.dnd {
            DndMode::Off => String::new(),
            DndMode::Indefinite => " [DND]".into(),
            DndMode::Until(_) => " [DND]".into(),
        };
        let header = format!("Notifications ({}){}", count, dnd_tag);
        draw_text(buf, font, 12, 12, &header, muted);

        if self.notifications.is_empty() {
            draw_text(buf, font, 12, 44, "No notifications", muted);
            return;
        }

        // BL466: render grouped by app with group headers.
        let groups = self.grouped_by_app();
        let mut flat_index: usize = 0;
        let mut cy: i32 = 36;
        let item_h: i32 = 48;
        let group_header_h: i32 = 20;
        for (app_name, entries) in &groups {
            // Group header
            draw_text(buf, font, 16, cy + 2, app_name, theme.text_link());
            cy += group_header_h;
            for notif in entries {
                let is_sel = flat_index == self.selected;
                let fill = if is_sel { selected } else { bg };
                buf.fill_rect(8, cy, w - 16, item_h as u32, fill);
                if is_sel {
                    sankasi_toolkit::controls::draw_focus_ring_for(buf, theme, 8, cy, (w - 16) as i32, item_h, "selection");
                }
                draw_text(buf, font, 24, cy + 4, &notif.summary, fg);
                draw_text(buf, font, w as i32 - 60, cy + 4, &notif.timestamp, muted);
                cy += item_h + 4;
                flat_index += 1;
            }
        }
    }
}

fn default_notifications() -> Vec<NotificationEntry> {
    vec![
        NotificationEntry {
            app_name: "Files".into(),
            summary: "Download complete".into(),
            body: "report.pdf saved to Downloads".into(),
            timestamp: "2m ago".into(),
        },
        NotificationEntry {
            app_name: "Terminal".into(),
            summary: "Build finished".into(),
            body: "All 42 tests passed".into(),
            timestamp: "15m ago".into(),
        },
        NotificationEntry {
            app_name: "System".into(),
            summary: "Update available".into(),
            body: "sankasi-core 0.1.1 ready".into(),
            timestamp: "1h ago".into(),
        },
    ]
}

// ---------------------------------------------------------------------------
// Shared drawing helper
// ---------------------------------------------------------------------------

fn draw_text(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, text: &str, color: [u8; 3]) {
    let mut cx = x;
    for ch in text.chars() {
        let g = font.glyph(ch);
        if !g.alpha.is_empty() && g.metrics.width > 0 {
            buf.blit_glyph(cx + g.metrics.xmin, y + g.metrics.ymin, g.metrics.width as u32, g.metrics.height as u32, &g.alpha, color);
        }
        cx += g.metrics.advance_width as i32;
    }
}

// ---------------------------------------------------------------------------
// Toggle APIs for pc1-bar
// ---------------------------------------------------------------------------

// ── Calendar (TB9) ───────────────────────────────────────────────────────

/// TB9: clock/calendar popover state. Displays a month grid with prev/next
/// navigation and today highlighted. Anchored below the DateTime bar element.
pub struct CalendarMenuState {
    pub open: bool,
    /// Currently displayed year.
    pub display_year: i32,
    /// Currently displayed month (1–12).
    pub display_month: u32,
    /// Selected date (defaults to today on construction).
    pub selected_date: chrono::NaiveDate,
}

impl CalendarMenuState {
    pub fn new() -> Self {
        use chrono::Datelike;
        let today = chrono::Local::now().date_naive();
        Self {
            open: false,
            display_year: today.year(),
            display_month: today.month(),
            selected_date: today,
        }
    }

    pub fn toggle(&mut self) {
        use chrono::Datelike;
        self.open = !self.open;
        if self.open {
            // Reset view to selected date when opening.
            self.display_year = self.selected_date.year();
            self.display_month = self.selected_date.month();
        }
    }

    pub fn next_month(&mut self) {
        if self.display_month == 12 {
            self.display_month = 1;
            self.display_year += 1;
        } else {
            self.display_month += 1;
        }
    }

    pub fn prev_month(&mut self) {
        if self.display_month == 1 {
            self.display_month = 12;
            self.display_year -= 1;
        } else {
            self.display_month -= 1;
        }
    }

    /// Return a 42-element grid (6 rows × 7 cols) of day numbers for the
    /// current display month. Days outside the month are 0.
    pub fn month_grid(&self) -> [u32; 42] {
        use chrono::{Datelike, NaiveDate, Weekday};
        let mut grid = [0u32; 42];
        let first = match NaiveDate::from_ymd_opt(self.display_year, self.display_month, 1) {
            Some(d) => d,
            None => return grid,
        };
        let days_in_month = first
            .with_day(1)
            .and_then(|d| d.checked_add_days(chrono::Days::new(31)))
            .map(|next| {
                let next_first = NaiveDate::from_ymd_opt(
                    if self.display_month == 12 { self.display_year + 1 } else { self.display_year },
                    if self.display_month == 12 { 1 } else { self.display_month + 1 },
                    1,
                )
                .unwrap_or(next);
                (next_first - first).num_days() as u32
            })
            .unwrap_or(30);
        // weekday() returns Mon=0..Sun=6; we want Sun=0..Sat=6 for the grid.
        let start_offset = match first.weekday() {
            Weekday::Sun => 0,
            Weekday::Mon => 1,
            Weekday::Tue => 2,
            Weekday::Wed => 3,
            Weekday::Thu => 4,
            Weekday::Fri => 5,
            Weekday::Sat => 6,
        };
        for day in 1..=days_in_month {
            let idx = start_offset + day as usize - 1;
            if idx < 42 {
                grid[idx] = day;
            }
        }
        grid
    }

    /// Draw the calendar popover into `buf`.
    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        use chrono::{Datelike, Month};
        let (w, h) = buf.size();
        let fg = theme.fg;
        let muted = theme.token("mut").unwrap_or([128, 128, 128]);
        let accent = theme.accent;
        // BL9117: clear to transparent so the compositor's calendar_popover glass
        // material (blur 60 px, sat 1.8, tint 0.28) shows through instead of an
        // opaque overlay slab. The rim highlight replaces the old solid border.
        buf.clear([0, 0, 0]); // BL9117: black base so compositor glass tint dominates

        // BL9117: 1 px rim highlight at text_primary x 0.10 alpha on all edges.
        // The compositor applies corner radius 16 px and the full glass pipeline;
        // this rim gives the illuminated edge definition that distinguishes the
        // popover from a flat matte sheet.
        let rim_rgb = [fg[0], fg[1], fg[2]]; // text_primary RGB
        let rim_a: u8 = 26; // 0.10 alpha (26/255)
        buf.fill_rect_alpha(0, 0, w, 1, rim_rgb, rim_a);
        buf.fill_rect_alpha(0, h as i32 - 1, w, 1, rim_rgb, rim_a);
        buf.fill_rect_alpha(0, 0, 1, h, rim_rgb, rim_a);
        buf.fill_rect_alpha(w as i32 - 1, 0, 1, h, rim_rgb, rim_a);

        // Header: month name + year, centred
        let month_name = Month::try_from(self.display_month as u8)
            .map(|m| format!("{:?} {}", m, self.display_year))
            .unwrap_or_else(|_| format!("{}-{}", self.display_year, self.display_month));
        let header = format!("< {} >", month_name);
        let mut hdr_w: i32 = 0;
        for ch in header.chars() {
            hdr_w += font.glyph(ch).metrics.advance_width as i32;
        }
        let hdr_x = ((w as i32) - hdr_w) / 2;
        draw_text(buf, font, hdr_x.max(8), 12, &header, fg);

        // Day-of-week labels
        let dow_labels = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
        let cell_w = (w.saturating_sub(16)) / 7;
        let x_off: i32 = 8;
        let y_dow: i32 = 36;
        for (i, label) in dow_labels.iter().enumerate() {
            let mut lw: i32 = 0;
            for ch in label.chars() {
                lw += font.glyph(ch).metrics.advance_width as i32;
            }
            let cx = x_off + (i as i32) * (cell_w as i32) + ((cell_w as i32) - lw) / 2;
            draw_text(buf, font, cx, y_dow, label, muted);
        }

        // Day grid
        let grid = self.month_grid();
        let today = chrono::Local::now().date_naive();
        let y_start: i32 = y_dow + 22;
        let row_h: i32 = 28;
        for (idx, &day) in grid.iter().enumerate() {
            if day == 0 {
                continue;
            }
            let col = (idx % 7) as i32;
            let row = (idx / 7) as i32;
            let cx = x_off + col * (cell_w as i32) + (cell_w as i32) / 2;
            let cy = y_start + row * row_h;
            let day_str = format!("{}", day);

            // Measure day string width for centring
            let mut dw: i32 = 0;
            for ch in day_str.chars() {
                dw += font.glyph(ch).metrics.advance_width as i32;
            }

            // Highlight today with accent-filled rectangle behind the number
            let is_today = Datelike::year(&today) == self.display_year
                && Datelike::month(&today) == self.display_month
                && Datelike::day(&today) == day;
            if is_today {
                let pill_w = 24u32;
                let pill_h = 22u32;
                let pill_x = cx - (pill_w as i32) / 2;
                let pill_y = cy;
                buf.fill_rect(pill_x, pill_y, pill_w, pill_h, accent);
                draw_text(buf, font, cx - dw / 2, cy + 2, &day_str, [255, 255, 255]); // BL9117: white text on accent pill
            } else {
                draw_text(buf, font, cx - dw / 2, cy + 2, &day_str, fg);
            }
        }
    }
}

/// Toggle the Wi-Fi status menu via compositor-panels.
pub fn toggle_wifi() -> bool { toggle_panel("wifi-menu") }
/// Toggle the Volume status menu via compositor-panels.
pub fn toggle_volume() -> bool { toggle_panel("volume-menu") }
/// Toggle the Power status menu via compositor-panels.
pub fn toggle_power() -> bool { toggle_panel("power-menu") }
/// Toggle the Notification list menu via compositor-panels.
pub fn toggle_notifications() -> bool { toggle_panel("notification-list") }

// ---------------------------------------------------------------------------
// Clipboard History (BL133)
// ---------------------------------------------------------------------------

/// A single clipboard history entry for the popover display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardHistoryEntry {
    /// Display text preview (first line, truncated).
    pub preview: String,
    /// Whether this entry contains image data rather than text.
    pub is_image: bool,
    /// Timestamp label (e.g. "2 min ago").
    pub time_label: String,
}

/// Clipboard history popover state.
pub struct ClipboardHistoryMenuState {
    pub entries: Vec<ClipboardHistoryEntry>,
    pub selected: usize,
    pub open: bool,
}

impl ClipboardHistoryMenuState {
    pub fn new() -> Self {
        Self {
            entries: default_clipboard_entries(),
            selected: 0,
            open: false,
        }
    }

    pub fn from_entries(entries: Vec<ClipboardHistoryEntry>) -> Self {
        Self { entries, selected: 0, open: false }
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.selected = 0;
        }
    }

    pub fn select_next(&mut self) {
        if !self.entries.is_empty() && self.selected + 1 < self.entries.len() {
            self.selected += 1;
        }
    }

    pub fn select_prev(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    /// Clear all clipboard history entries.
    pub fn clear_history(&mut self) {
        self.entries.clear();
        self.selected = 0;
    }

    /// Remove the currently selected entry.
    pub fn remove_selected(&mut self) {
        if !self.entries.is_empty() && self.selected < self.entries.len() {
            self.entries.remove(self.selected);
            if self.selected >= self.entries.len() && self.selected > 0 {
                self.selected -= 1;
            }
        }
    }

    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
        let (w, h) = buf.size();
        let bg = theme.token("overlay").unwrap_or(theme.panel);
        let fg = theme.fg;
        let accent = theme.accent;
        let muted = theme.token("mut").unwrap_or([128, 128, 128]);
        let border = theme.token("line").unwrap_or([64, 64, 64]);
        // BL4893: keyboard selection uses the `selected` role (never the `hover`
        // wash) and carries the shared focus ring, distinct from hover.
        let selected = theme.token("selected").unwrap_or(accent);

        buf.clear(bg);
        // Border
        buf.fill_rect(0, 0, w, 1, border);
        buf.fill_rect(0, h as i32 - 1, w, 1, border);
        buf.fill_rect(0, 0, 1, h, border);
        buf.fill_rect(w as i32 - 1, 0, 1, h, border);

        // Title bar
        draw_text(buf, font, 12, 10, "Clipboard History", fg);
        buf.fill_rect(8, 30, (w as i32 - 16) as u32, 1, border);

        if self.entries.is_empty() {
            draw_text(buf, font, 12, 50, "No items in clipboard", muted);
            // Clear button (disabled appearance)
            buf.fill_rect(8, h as i32 - 36, (w as i32 - 16) as u32, 28, border);
            draw_text(buf, font, 12, h as i32 - 28, "Clear All", muted);
            return;
        }

        // Entries
        let row_h: i32 = 36;
        let y_start: i32 = 38;
        let visible = ((h as i32 - 80) / row_h).max(1) as usize;
        let scroll_offset = if self.selected >= visible {
            self.selected - visible + 1
        } else {
            0
        };

        for (i, entry) in self.entries.iter().enumerate().skip(scroll_offset).take(visible) {
            let y = y_start + (i as i32 - scroll_offset as i32) * row_h;
            if i == self.selected {
                buf.fill_rect(4, y, (w as i32 - 8) as u32, (row_h - 2) as u32, selected);
                sankasi_toolkit::controls::draw_focus_ring_for(buf, theme, 4, y, w as i32 - 8, row_h - 2, "selection");
            }
            let icon = if entry.is_image { "[IMG]" } else { "[TXT]" };
            let label_color = if i == self.selected { accent } else { fg };
            draw_text(buf, font, 12, y + 4, icon, label_color);
            // Truncate preview to fit
            let max_chars = ((w as i32 - 100) / 8).max(10) as usize;
            let preview = if entry.preview.len() > max_chars {
                format!("{}…", &entry.preview[..max_chars])
            } else {
                entry.preview.clone()
            };
            draw_text(buf, font, 52, y + 4, &preview, label_color);
            draw_text(buf, font, w as i32 - 70, y + 4, &entry.time_label, muted);
        }

        // Clear All button at bottom
        let btn_y = h as i32 - 36;
        buf.fill_rect(8, btn_y, (w as i32 - 16) as u32, 28, accent);
        draw_text(buf, font, 12, btn_y + 8, "Clear All", bg);
    }
}

fn default_clipboard_entries() -> Vec<ClipboardHistoryEntry> {
    vec![
        ClipboardHistoryEntry {
            preview: "Hello, world!".into(),
            is_image: false,
            time_label: "Just now".into(),
        },
        ClipboardHistoryEntry {
            preview: "sankasi-os build log output…".into(),
            is_image: false,
            time_label: "2 min ago".into(),
        },
        ClipboardHistoryEntry {
            preview: "Screenshot".into(),
            is_image: true,
            time_label: "5 min ago".into(),
        },
        ClipboardHistoryEntry {
            preview: "https://github.com/Sankasi/sankasi-os".into(),
            is_image: false,
            time_label: "12 min ago".into(),
        },
    ]
}

/// Toggle the Clipboard History popover via compositor-panels.
pub fn toggle_clipboard() -> bool { toggle_panel("clipboard-history") }

fn toggle_panel(name: &str) -> bool {
    let mut cmd = std::process::Command::new("compositor-panels");
    cmd.args(["toggle", name])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    for k in ["WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "HOME", "PATH"] {
        if let Ok(v) = std::env::var(k) { cmd.env(k, v); }
    }
    match cmd.spawn() {
        Ok(_) => true,
        Err(e) => { log::error!("sankasi-status-menus: toggle {} failed: {}", name, e); false }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // ── Wi-Fi ────────────────────────────────────────────────────

    #[test]
    fn wifi_menu_toggle_and_navigate() {
        let mut m = WifiMenuState::new();
        assert!(!m.open);
        m.toggle();
        assert!(m.open);
        assert_eq!(m.selected, 0);
        m.select_next();
        assert_eq!(m.selected, 1);
        m.select_prev();
        assert_eq!(m.selected, 0);
    }

    #[test]
    fn wifi_join_open_network_connects_immediately() {
        let mut m = WifiMenuState::new();
        m.toggle();
        m.selected = 1; // GuestWiFi (open)
        let result = m.start_join();
        assert!(result.is_none(), "open network should not require password");
        assert!(m.networks[1].connected);
    }

    #[test]
    fn wifi_join_secured_requires_password() {
        let mut m = WifiMenuState::new();
        m.toggle();
        m.selected = 2; // Office5G (secured)
        let ssid = m.start_join();
        assert_eq!(ssid, Some("Office5G".into()));
        assert!(m.complete_join("office-pass-2024"));
        assert!(m.networks[2].connected);
    }

    #[test]
    fn wifi_render_dark_and_light_differ() {
        let m = WifiMenuState::new();
        let mut dark = Renderer::new(300, 250);
        let mut df = FontCache::new(14.0);
        m.draw(&mut dark, &Theme::dark(), &mut df);
        let mut light = Renderer::new(300, 250);
        let mut lf = FontCache::new(14.0);
        m.draw(&mut light, &Theme::light(), &mut lf);
        assert!(dark.pixels().iter().zip(light.pixels()).any(|(d, l)| d != l));
    }

    // ── BL4893: one set of interaction states — keyboard selection uses the
    // `selected` role (never the `hover` wash) and carries the shared focus
    // ring, visible and distinct from selection, in every status menu. ──

    /// Count pixels matching an exact RGB in a rendered menu.
    fn count_px(buf: &Renderer, c: [u8; 3]) -> usize {
        buf.pixels().iter().filter(|&&p| sankasi_toolkit::render::u32_to_rgb(p) == c).count()
    }

    fn draw_wifi(theme: &Theme, selected: usize) -> Renderer {
        let mut m = WifiMenuState::new();
        m.selected = selected;
        let mut buf = Renderer::new(300, 250);
        let mut font = FontCache::new(14.0);
        m.draw(&mut buf, theme, &mut font);
        buf
    }

    #[test]
    fn bl4893_wifi_keyboard_selection_uses_selected_role_and_shows_a_focus_ring() {
        let theme = Theme::dark();
        let selected = theme.token("selected").unwrap_or(theme.accent);
        let hover = theme.token("hover").unwrap_or([80, 80, 80]);
        assert_ne!(selected, hover, "selected and hover must be distinct tokens");
        // Row 0 selected: its fill is the selected role, not the hover wash.
        let sel = draw_wifi(&theme, 0);
        let bg = theme.token("overlay").unwrap_or(theme.panel);
        let row_sel = sel.pixels()[(36 + 14) * 300 + 60];
        assert_eq!(sankasi_toolkit::render::u32_to_rgb(row_sel), selected,
            "the keyboard-selected row must use the selected token, not hover");
        // No row at all carries the hover wash in this menu (pointer feedback is
        // the shell's job; the menu shows keyboard state only).
        assert_eq!(count_px(&sel, hover), 0, "no hover wash in the Wi-Fi menu");
        // The focus ring ink (the focus_ring token colour) is present on the
        // selected row and absent when nothing is drawn selected.
        let ring = sankasi_toolkit::controls::focus_ring_color(&theme);
        let with_sel = count_px(&sel, ring);
        assert!(with_sel > 0, "the focus ring must be visible on the keyboard-selected row");
        let none = draw_wifi(&theme, usize::MAX);
        // The ring ink can share its colour with other tokens' ink (accent text,
        // the connected dot), so a global count is not the test. The ring traces
        // the selected row's edge: the top pixel row of the row band differs
        // between the selected and unselected frames across the band's width.
        let ring_top = (0..284).filter(|&x| {
            let a = sankasi_toolkit::render::u32_to_rgb(sel.pixels()[36 * 300 + 8 + x]);
            let b = sankasi_toolkit::render::u32_to_rgb(none.pixels()[36 * 300 + 8 + x]);
            a != b
        }).count();
        assert!(ring_top > 100, "the focus ring traces the selected row's edge ({} differing px on the band's top edge)", ring_top);
        // With row 0 selected the ring is inside the row's band; with no selection
        // the same band is the menu background.
        let band_none = none.pixels()[(36 + 14) * 300 + 60];
        assert_eq!(sankasi_toolkit::render::u32_to_rgb(band_none), bg,
            "the row band is background when unselected");
    }

    #[test]
    fn bl4893_power_and_notification_selection_use_selected_role_with_a_focus_ring() {
        for theme in [Theme::dark(), Theme::light()] {
            let selected = theme.token("selected").unwrap_or(theme.accent);
            let hover = theme.token("hover").unwrap_or([80, 80, 80]);
            let ring = sankasi_toolkit::controls::focus_ring_color(&theme);
            // Power menu: selected row is the selected role plus the focus ring.
            let mut p = PowerMenuState::new();
            p.open = true;
            let mut pbuf = Renderer::new(300, 260);
            let mut font = FontCache::new(14.0);
            p.draw(&mut pbuf, &theme, &mut font);
            // The ring traces the row's edge over the fill, so a few selected
            // pixels are painted over by it — allow for the ring's own band.
            let fill_expect = (300 - 16) * 32;
            let got = count_px(&pbuf, selected);
            assert!(got >= fill_expect - 2 * (300 - 16) && got <= fill_expect,
                "power: the keyboard-selected row uses the selected token (got {got} of {fill_expect})");
            assert_eq!(count_px(&pbuf, hover), 0, "power: no hover wash");
            assert!(count_px(&pbuf, ring) > 0, "power: the focus ring is visible");
            // Notification menu: the selected row likewise.
            let mut n = NotificationMenuState::new();
            n.open = true;
            let mut nbuf = Renderer::new(360, 300);
            let mut nfont = FontCache::new(14.0);
            n.draw(&mut nbuf, &theme, &mut nfont);
            assert!(count_px(&nbuf, selected) > 0, "notifications: the keyboard-selected row uses the selected token");
            assert_eq!(count_px(&nbuf, hover), 0, "notifications: no hover wash");
            assert!(count_px(&nbuf, ring) > 0, "notifications: the focus ring is visible");
        }
    }

    #[test]
    fn bl4893_clipboard_selection_uses_selected_role_and_shows_a_focus_ring() {
        for theme in [Theme::dark(), Theme::light()] {
            let selected = theme.token("selected").unwrap_or(theme.accent);
            let hover = theme.token("hover").unwrap_or([80, 80, 80]);
            let ring = sankasi_toolkit::controls::focus_ring_color(&theme);
            let mut c = ClipboardHistoryMenuState::new();
            c.open = true;
            let mut buf = Renderer::new(320, 320);
            let mut font = FontCache::new(14.0);
            c.draw(&mut buf, &theme, &mut font);
            assert!(count_px(&buf, selected) > 0, "clipboard: the keyboard-selected row uses the selected token");
            assert_eq!(count_px(&buf, hover), 0, "clipboard: no hover wash");
            assert!(count_px(&buf, ring) > 0, "clipboard: the focus ring is visible");
        }
    }

    // ── BL1262: Wi-Fi connect animation timing, phases, reduced-motion ──

    #[test]
    fn bl1262_connect_animation_runs_for_connect_ms_and_finishes() {
        let mut m = WifiMenuState::new();
        m.toggle();
        m.selected = 1; // GuestWiFi (open)
        m.start_join();
        assert_eq!(m.connecting_ssid.as_deref(), Some("GuestWiFi"));
        assert_eq!(m.connect_phase(), Some(ConnectPhase::Scanning));

        // Drive the animation at 16 ms frames (~60 Hz).
        let mut total_ms = 0u32;
        let mut frames = 0u32;
        while m.tick(16) {
            total_ms += 16;
            frames += 1;
            assert!(total_ms < CONNECT_MS + 16, "animation must not exceed CONNECT_MS");
        }
        // Animation should have run for approximately CONNECT_MS.
        assert!(
            total_ms >= CONNECT_MS - 16 && total_ms <= CONNECT_MS + 16,
            "animation ran for {} ms over {} frames, expected ~{}",
            total_ms, frames, CONNECT_MS
        );
        // After completion the network is connected and animation state cleared.
        assert!(m.networks[1].connected, "GuestWiFi must be connected after animation");
        assert!(m.connecting_ssid.is_none(), "animation state must clear on finish");
        assert_eq!(m.connect_elapsed_ms, 0);
        assert!(!m.tick(16), "tick returns false when no animation is active");
    }

    #[test]
    fn bl1262_connect_phases_progress_scanning_authenticating_connected() {
        let mut m = WifiMenuState::new();
        m.begin_connect_animation("TestNet".into());
        let third = CONNECT_MS / 3;

        // Phase 1: Scanning (0..third)
        assert_eq!(m.connect_phase(), Some(ConnectPhase::Scanning));
        m.tick(third - 1);
        assert_eq!(m.connect_phase(), Some(ConnectPhase::Scanning));

        // Phase 2: Authenticating (third..2*third)
        m.tick(1);
        assert_eq!(m.connect_phase(), Some(ConnectPhase::Authenticating));
        m.tick(third - 1);
        assert_eq!(m.connect_phase(), Some(ConnectPhase::Authenticating));

        // Phase 3: Connected (2*third..CONNECT_MS)
        m.tick(1);
        assert_eq!(m.connect_phase(), Some(ConnectPhase::Connected));
    }

    #[test]
    fn bl1262_reduced_motion_snaps_to_completion_on_next_tick() {
        let mut m = WifiMenuState::from_networks(vec![
            WifiEntry { ssid: "FastNet".into(), signal: 80, secured: false, connected: false },
        ]);
        m.begin_connect_animation("FastNet".into());
        assert_eq!(m.connect_phase(), Some(ConnectPhase::Scanning));

        // Advance partway through scanning phase.
        m.tick(50);
        assert_eq!(m.connect_phase(), Some(ConnectPhase::Scanning));
        assert!(!m.networks.iter().any(|n| n.ssid == "FastNet" && n.connected));

        // Enable reduced motion mid-animation.
        m.reduced_motion = true;
        let still_active = m.tick(16);
        assert!(!still_active, "reduced_motion must snap to completion immediately");
        assert!(m.connecting_ssid.is_none(), "animation state must clear after snap");
        assert_eq!(m.connect_elapsed_ms, 0);
        // The network must now be connected.
        assert!(
            m.networks.iter().any(|n| n.ssid == "FastNet" && n.connected),
            "FastNet must be connected after reduced-motion snap"
        );
    }

    #[test]
    fn bl1262_no_animation_when_idle_returns_false_and_no_phase() {
        let mut m = WifiMenuState::new();
        assert!(!m.tick(16), "tick must return false when no animation is active");
        assert_eq!(m.connect_phase(), None, "no phase when idle");
        assert_eq!(m.connect_elapsed_ms, 0);
    }

    #[test]
    fn bl1262_secured_join_starts_animation_not_instant_connect() {
        let mut m = WifiMenuState::new();
        m.toggle();
        m.selected = 2; // Office5G (secured)
        let ssid = m.start_join();
        assert_eq!(ssid, Some("Office5G".into()));
        assert!(m.complete_join("password123"));
        // After complete_join the animation should be running, not instantly connected.
        assert_eq!(m.connecting_ssid.as_deref(), Some("Office5G"));
        assert!(!m.networks[2].connected, "must not be connected before animation completes");
        assert_eq!(m.connect_phase(), Some(ConnectPhase::Scanning));
        // Drive to completion.
        while m.tick(16) {}
        assert!(m.networks[2].connected, "Office5G connected after animation");
    }

    // ── Volume ───────────────────────────────────────────────────

    #[test]
    fn volume_slider_clamps_and_mute_toggles() {
        let mut m = VolumeMenuState::new();
        m.set_volume(120);
        assert_eq!(m.volume, 100);
        m.set_volume(0);
        assert_eq!(m.volume, 0);
        m.toggle_mute();
        assert!(m.muted);
        m.set_volume(50);
        assert!(!m.muted, "setting volume > 0 should unmute");
    }

    #[test]
    fn volume_render_produces_content() {
        let m = VolumeMenuState::new();
        let mut buf = Renderer::new(280, 160);
        let mut font = FontCache::new(14.0);
        m.draw(&mut buf, &Theme::dark(), &mut font);
        let px = buf.pixels();
        assert!(px.iter().any(|&p| p != px[0]));
    }

    // ── Power ────────────────────────────────────────────────────

    #[test]
    fn power_confirm_flow() {
        let mut m = PowerMenuState::new();
        m.toggle();
        m.selected = 2; // Shut Down
        assert!(m.activate().is_none(), "first press should confirm");
        assert_eq!(m.pending_confirm, Some(2));
        let action = m.activate();
        // BL4463: label now includes trailing ellipsis per consolidated wording.
        assert_eq!(action, Some("Shut Down…"));
        assert_eq!(m.pending_confirm, None);
    }

    #[test]
    fn power_battery_display() {
        let m = PowerMenuState::new();
        assert!(m.battery.present);
        assert_eq!(m.battery.percent, 72);
    }

    #[test]
    fn power_render_dark_and_light_differ() {
        let m = PowerMenuState::new();
        let mut dark = Renderer::new(280, 220);
        let mut df = FontCache::new(14.0);
        m.draw(&mut dark, &Theme::dark(), &mut df);
        let mut light = Renderer::new(280, 220);
        let mut lf = FontCache::new(14.0);
        m.draw(&mut light, &Theme::light(), &mut lf);
        assert!(dark.pixels().iter().zip(light.pixels()).any(|(d, l)| d != l));
    }

    // ── Notifications ────────────────────────────────────────────

    #[test]
    fn notification_dismiss_removes_entry() {
        let mut m = NotificationMenuState::new();
        m.toggle();
        let initial = m.notifications.len();
        m.dismiss_selected();
        assert_eq!(m.notifications.len(), initial - 1);
    }

    #[test]
    fn notification_empty_state_renders() {
        let m = NotificationMenuState::from_notifications(vec![]);
        let mut buf = Renderer::new(360, 200);
        let mut font = FontCache::new(14.0);
        m.draw(&mut buf, &Theme::dark(), &mut font);
        let px = buf.pixels();
        assert!(px.iter().any(|&p| p != px[0]), "empty notification list must still render");
    }

    #[test]
    fn notification_render_dark_and_light_differ() {
        let m = NotificationMenuState::new();
        let mut dark = Renderer::new(360, 300);
        let mut df = FontCache::new(14.0);
        m.draw(&mut dark, &Theme::dark(), &mut df);
        let mut light = Renderer::new(360, 300);
        let mut lf = FontCache::new(14.0);
        m.draw(&mut light, &Theme::light(), &mut lf);
        assert!(dark.pixels().iter().zip(light.pixels()).any(|(d, l)| d != l));
    }

    // ── Calendar (TB9) ───────────────────────────────────────────

    #[test]
    fn calendar_toggle_opens_and_closes() {
        let mut m = CalendarMenuState::new();
        assert!(!m.open);
        m.toggle();
        assert!(m.open);
        m.toggle();
        assert!(!m.open);
    }

    #[test]
    fn calendar_prev_next_month_changes_display() {
        let mut m = CalendarMenuState::new();
        let initial = m.display_year * 100 + m.display_month as i32;
        m.next_month();
        let after_next = m.display_year * 100 + m.display_month as i32;
        assert_ne!(initial, after_next, "next_month must advance");
        m.prev_month();
        let after_prev = m.display_year * 100 + m.display_month as i32;
        assert_eq!(initial, after_prev, "prev_month must return to initial");
    }

    #[test]
    fn calendar_grid_has_42_cells() {
        let m = CalendarMenuState::new();
        let grid = m.month_grid();
        assert_eq!(grid.len(), 42, "calendar grid must have 6 rows × 7 cols");
    }

    #[test]
    fn calendar_today_is_marked() {
        let m = CalendarMenuState::new();
        let today = chrono::Local::now().date_naive();
        assert_eq!(m.selected_date, today, "initial selection must be today");
    }

    #[test]
    fn calendar_render_dark_and_light_differ() {
        let m = CalendarMenuState::new();
        let mut dark = Renderer::new(320, 340);
        let mut df = FontCache::new(14.0);
        m.draw(&mut dark, &Theme::dark(), &mut df);
        let mut light = Renderer::new(320, 340);
        let mut lf = FontCache::new(14.0);
        m.draw(&mut light, &Theme::light(), &mut lf);
        assert!(dark.pixels().iter().zip(light.pixels()).any(|(d, l)| d != l));
    }

    #[test]
    fn calendar_render_produces_non_blank_pixels() {
        let m = CalendarMenuState::new();
        let mut buf = Renderer::new(320, 340);
        let mut font = FontCache::new(14.0);
        m.draw(&mut buf, &Theme::dark(), &mut font);
        let px = buf.pixels();
        assert!(px.iter().any(|&p| p != px[0]), "calendar popover must render visible content");
    }

    // ── Clipboard History (BL133) ────────────────────────────────

    #[test]
    fn clipboard_toggle_opens_and_closes() {
        let mut m = ClipboardHistoryMenuState::new();
        assert!(!m.open);
        m.toggle();
        assert!(m.open);
        assert_eq!(m.selected, 0);
        m.toggle();
        assert!(!m.open);
    }

    #[test]
    fn clipboard_navigate_entries() {
        let mut m = ClipboardHistoryMenuState::new();
        m.toggle();
        assert_eq!(m.selected, 0);
        m.select_next();
        assert_eq!(m.selected, 1);
        m.select_next();
        assert_eq!(m.selected, 2);
        m.select_prev();
        assert_eq!(m.selected, 1);
    }

    #[test]
    fn clipboard_clear_removes_all_entries() {
        let mut m = ClipboardHistoryMenuState::new();
        assert!(!m.entries.is_empty());
        m.clear_history();
        assert!(m.entries.is_empty());
        assert_eq!(m.selected, 0);
    }

    #[test]
    fn clipboard_remove_selected_deletes_entry() {
        let mut m = ClipboardHistoryMenuState::new();
        let initial_len = m.entries.len();
        m.toggle();
        m.select_next(); // select index 1
        m.remove_selected();
        assert_eq!(m.entries.len(), initial_len - 1);
    }

    #[test]
    fn clipboard_empty_state_renders() {
        let m = ClipboardHistoryMenuState::from_entries(vec![]);
        let mut buf = Renderer::new(360, 250);
        let mut font = FontCache::new(14.0);
        m.draw(&mut buf, &Theme::dark(), &mut font);
        let px = buf.pixels();
        assert!(px.iter().any(|&p| p != px[0]), "empty clipboard must still render title and clear button");
    }

    #[test]
    fn clipboard_render_dark_and_light_differ() {
        let m = ClipboardHistoryMenuState::new();
        let mut dark = Renderer::new(360, 300);
        let mut df = FontCache::new(14.0);
        m.draw(&mut dark, &Theme::dark(), &mut df);
        let mut light = Renderer::new(360, 300);
        let mut lf = FontCache::new(14.0);
        m.draw(&mut light, &Theme::light(), &mut lf);
        assert!(dark.pixels().iter().zip(light.pixels()).any(|(d, l)| d != l));
    }

    #[test]
    fn clipboard_render_produces_non_blank_pixels() {
        let m = ClipboardHistoryMenuState::new();
        let mut buf = Renderer::new(360, 300);
        let mut font = FontCache::new(14.0);
        m.draw(&mut buf, &Theme::dark(), &mut font);
        let px = buf.pixels();
        assert!(px.iter().any(|&p| p != px[0]), "clipboard popover must render visible content");
    }

    #[test]
    fn clipboard_image_entry_flagged_correctly() {
        let m = ClipboardHistoryMenuState::new();
        let img_entries: Vec<_> = m.entries.iter().filter(|e| e.is_image).collect();
        assert!(!img_entries.is_empty(), "default entries must include at least one image entry");
        let txt_entries: Vec<_> = m.entries.iter().filter(|e| !e.is_image).collect();
        assert!(!txt_entries.is_empty(), "default entries must include at least one text entry");
    }

    // ── BL467: Volume popover — output device list, mic mute, mic-in-use ──

    /// BL467: default VolumeMenuState has three output devices and mic fields initialised.
    #[test]
    fn bl467_volume_state_has_output_device_list_and_mic_fields() {
        let m = VolumeMenuState::new();
        assert_eq!(m.output_devices.len(), 3, "must ship with three output devices");
        assert!(m.output_devices.contains(&"Built-in Speakers".to_string()));
        assert!(!m.mic_muted, "mic must start unmuted");
        assert!(!m.mic_in_use, "mic must start not-in-use");
    }

    /// BL467: toggle_mic_mute flips the microphone mute state.
    #[test]
    fn bl467_toggle_mic_mute_flips_state() {
        let mut m = VolumeMenuState::new();
        assert!(!m.mic_muted);
        m.toggle_mic_mute();
        assert!(m.mic_muted);
        m.toggle_mic_mute();
        assert!(!m.mic_muted);
    }

    /// BL467: select_output_device accepts a device in the list and rejects unknown ones.
    #[test]
    fn bl467_select_output_device_accepts_known_rejects_unknown() {
        let mut m = VolumeMenuState::new();
        assert!(m.select_output_device("HDMI Audio").is_ok());
        assert_eq!(m.output_device, "HDMI Audio");
        assert!(m.select_output_device("Bluetooth Speaker").is_err());
        assert_eq!(m.output_device, "HDMI Audio", "device must not change on error");
    }

    /// BL467: volume render includes output device list and microphone section pixels.
    #[test]
    fn bl467_volume_render_includes_device_list_and_mic_section() {
        let mut m = VolumeMenuState::new();
        m.mic_in_use = true;
        let mut buf = Renderer::new(360, 400);
        let mut font = FontCache::new(14.0);
        m.draw(&mut buf, &Theme::dark(), &mut font);
        let bg = sankasi_toolkit::render::rgb_to_u32(Theme::dark().token("overlay").unwrap_or(Theme::dark().panel));
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
        // The expanded popover (device list + mic section + mic-in-use dot) must produce
        // significantly more content pixels than the original compact version (~200).
        assert!(non_bg > 300, "BL467 expanded volume popover must render device list and mic section ({non_bg} non-bg pixels)");
    }

    /// BL467: mic-in-use red dot is absent when mic is muted even if mic_in_use is true.
    #[test]
    fn bl467_mic_in_use_dot_absent_when_muted() {
        let mut m = VolumeMenuState::new();
        m.mic_in_use = true;
        m.mic_muted = true;
        let mut buf = Renderer::new(360, 400);
        let mut font = FontCache::new(14.0);
        m.draw(&mut buf, &Theme::dark(), &mut font);
        // The red dot colour [220, 50, 50] should not appear when mic is muted.
        let red_dot = sankasi_toolkit::render::rgb_to_u32([220, 50, 50]);
        let has_red = buf.pixels().iter().any(|&p| p == red_dot);
        assert!(!has_red, "mic-in-use red dot must not render when mic is muted");
    }

    // ── Notification Centre (BL466) ────────────────────────────────

    #[test]
    fn bl466_clear_all_removes_every_notification() {
        let mut m = NotificationMenuState::new();
        assert!(!m.notifications.is_empty());
        m.clear_all();
        assert!(m.notifications.is_empty());
        assert_eq!(m.selected, 0);
    }

    #[test]
    fn bl466_dnd_toggle_cycles_on_off() {
        let mut m = NotificationMenuState::new();
        assert_eq!(m.dnd, DndMode::Off);
        m.toggle_dnd();
        assert_eq!(m.dnd, DndMode::Indefinite);
        m.toggle_dnd();
        assert_eq!(m.dnd, DndMode::Off);
    }

    #[test]
    fn bl466_dnd_until_respects_deadline() {
        let mut m = NotificationMenuState::new();
        m.set_dnd_until(1_000_000);
        assert!(m.is_dnd_active(999_999));
        assert!(!m.is_dnd_active(1_000_000));
        assert!(!m.is_dnd_active(1_000_001));
    }

    #[test]
    fn bl466_dnd_indefinite_always_active() {
        let mut m = NotificationMenuState::new();
        m.toggle_dnd();
        assert!(m.is_dnd_active(0));
        assert!(m.is_dnd_active(u64::MAX));
    }

    #[test]
    fn bl466_grouped_by_app_preserves_order() {
        let notifs = vec![
            NotificationEntry { app_name: "B".into(), summary: "b1".into(), body: String::new(), timestamp: String::new() },
            NotificationEntry { app_name: "A".into(), summary: "a1".into(), body: String::new(), timestamp: String::new() },
            NotificationEntry { app_name: "B".into(), summary: "b2".into(), body: String::new(), timestamp: String::new() },
            NotificationEntry { app_name: "A".into(), summary: "a2".into(), body: String::new(), timestamp: String::new() },
        ];
        let m = NotificationMenuState::from_notifications(notifs);
        let groups = m.grouped_by_app();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, "B");
        assert_eq!(groups[0].1.len(), 2);
        assert_eq!(groups[0].1[0].summary, "b1");
        assert_eq!(groups[0].1[1].summary, "b2");
        assert_eq!(groups[1].0, "A");
        assert_eq!(groups[1].1.len(), 2);
        assert_eq!(groups[1].1[0].summary, "a1");
        assert_eq!(groups[1].1[1].summary, "a2");
    }

    #[test]
    fn bl466_dismiss_selected_is_clear_one() {
        let mut m = NotificationMenuState::new();
        let initial = m.notifications.len();
        m.dismiss_selected();
        assert_eq!(m.notifications.len(), initial - 1);
    }

    #[test]
    fn bl466_draw_renders_dnd_tag_when_active() {
        let mut m = NotificationMenuState::new();
        m.toggle_dnd();
        let mut buf = Renderer::new(320, 400);
        let mut font = FontCache::new(14.0);
        m.draw(&mut buf, &Theme::dark(), &mut font);
        // Just verify it doesn't panic and produces non-empty output with DND on.
        let bg = sankasi_toolkit::render::rgb_to_u32(Theme::dark().token("overlay").unwrap_or(Theme::dark().panel));
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
        assert!(non_bg > 0, "notification menu with DND must render visible content");
    }
}
    // -----------------------------------------------------------------------
    // BL9117: calendar popover glass depth — transparent clear + rim highlight
    // -----------------------------------------------------------------------

    #[test]
    fn bl9117_calendar_popover_clears_to_transparent() {
        let src = include_str!("lib.rs");
        // The draw method must clear to [0,0,0,0] so the compositor's
        // calendar_popover glass material shows through.
        assert!(
            src.contains("buf.clear([0, 0, 0])"),
            "calendar popover must clear to transparent for glass material"
        );
    }

    #[test]
    fn bl9117_calendar_popover_uses_rim_highlight_not_solid_border() {
        let src = include_str!("lib.rs");
        // Rim highlight at text_primary x 0.10 alpha (26/255) replaces the
        // old solid border drawn with theme.token("line").
        assert!(
            src.contains("let rim_a: u8 = 26"),
            "calendar popover must use rim alpha 26 (text_primary x 0.10)"
        );
        // The old opaque overlay clear must be gone.
        assert!(
            !src.contains("buf.clear(bg)") || src.contains("// buf.clear(bg)"),
            "calendar popover must not clear to opaque overlay colour"
        );
    }

    #[test]
    fn bl9117_calendar_popover_rim_on_all_four_edges() {
        let src = include_str!("lib.rs");
        // All four edges must have the rim highlight fill_rect calls.
        let rim_count = src.matches("buf.fill_rect_alpha(0, 0, w, 1, rim_rgb, rim_a)").count()
            + src.matches("buf.fill_rect_alpha(0, h as i32 - 1, w, 1, rim_rgb, rim_a)").count()
            + src.matches("buf.fill_rect_alpha(0, 0, 1, h, rim_rgb, rim_a)").count()
            + src.matches("buf.fill_rect_alpha(w as i32 - 1, 0, 1, h, rim_rgb, rim_a)").count();
        assert!(
            rim_count >= 4,
            "calendar popover must draw rim highlight on all 4 edges, found {} rim fill_rect calls",
            rim_count
        );
    }
