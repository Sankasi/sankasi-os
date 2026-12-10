//! BL2737: Remote Desktop pane — RDP/VNC server configuration in Settings > Sharing.
//!
//! Shows RDP/VNC server configuration: enable toggle, port display (default 3389/5900),
//! authentication method dropdown (password, SSH key, certificate), clipboard sharing
//! toggle, resolution limit dropdown; connection history list with IP, timestamp,
//! duration; firewall rule auto-created when enabled.
//! Design decision: port field read-only with copy button to prevent accidental change.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

// ---------------------------------------------------------------------------
// Configuration state
// ---------------------------------------------------------------------------

/// Authentication method for remote desktop connections.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthMethod {
    Password,
    SshKey,
    Certificate,
}

impl AuthMethod {
    pub fn label(&self) -> &'static str {
        match self {
            AuthMethod::Password => "Password",
            AuthMethod::SshKey => "SSH Key",
            AuthMethod::Certificate => "Certificate",
        }
    }

    /// All available auth methods for dropdown rendering.
    pub fn all() -> &'static [AuthMethod] {
        &[AuthMethod::Password, AuthMethod::SshKey, AuthMethod::Certificate]
    }
}

/// Resolution limit for remote desktop sessions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolutionLimit {
    Native,
    FullHd,   // 1920x1080
    Hd,       // 1280x720
    Sxga,     // 1280x1024
}

impl ResolutionLimit {
    pub fn label(&self) -> &'static str {
        match self {
            ResolutionLimit::Native => "Native",
            ResolutionLimit::FullHd => "1920×1080",
            ResolutionLimit::Hd => "1280×720",
            ResolutionLimit::Sxga => "1280×1024",
        }
    }

    pub fn all() -> &'static [ResolutionLimit] {
        &[
            ResolutionLimit::Native,
            ResolutionLimit::FullHd,
            ResolutionLimit::Hd,
            ResolutionLimit::Sxga,
        ]
    }
}

/// A single connection history entry.
#[derive(Clone, Debug, PartialEq)]
pub struct ConnectionRecord {
    /// Remote client IP address.
    pub ip: String,
    /// Connection start time as seconds since UNIX epoch.
    pub timestamp_secs: u64,
    /// Session duration in seconds.
    pub duration_secs: u64,
}

impl ConnectionRecord {
    /// Format the timestamp as a human-readable date/time string.
    pub fn formatted_time(&self) -> String {
        let secs = self.timestamp_secs;
        // Simple UTC formatting without chrono dependency.
        let days = secs / 86400;
        let remainder = secs % 86400;
        let hours = remainder / 3600;
        let minutes = (remainder % 3600) / 60;
        // Approximate date from days since epoch (2000-01-01 base for simplicity).
        let year = 1970 + (days / 365);
        let day_of_year = days % 365;
        let month = ((day_of_year / 30) + 1).min(12);
        let day = (day_of_year % 30) + 1;
        format!("{:04}-{:02}-{:02} {:02}:{:02}", year, month, day, hours, minutes)
    }

    /// Format the duration as "Xm Ys" or "Xh Ym".
    pub fn formatted_duration(&self) -> String {
        if self.duration_secs >= 3600 {
            let h = self.duration_secs / 3600;
            let m = (self.duration_secs % 3600) / 60;
            format!("{}h {}m", h, m)
        } else {
            let m = self.duration_secs / 60;
            let s = self.duration_secs % 60;
            format!("{}m {}s", m, s)
        }
    }
}

/// Remote desktop server configuration state.
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteDesktopConfig {
    /// Whether the remote desktop server is enabled.
    pub enabled: bool,
    /// RDP port (default 3389). Read-only in UI per security review.
    pub rdp_port: u16,
    /// VNC port (default 5900). Read-only in UI per security review.
    pub vnc_port: u16,
    /// Authentication method.
    pub auth_method: AuthMethod,
    /// Whether clipboard sharing between host and remote is enabled.
    pub clipboard_sharing: bool,
    /// Maximum resolution for remote sessions.
    pub resolution_limit: ResolutionLimit,
    /// Connection history (most recent first).
    pub connection_history: Vec<ConnectionRecord>,
    /// Whether a firewall rule was auto-created (tracked for UI feedback).
    pub firewall_rule_active: bool,
}

impl Default for RemoteDesktopConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            rdp_port: 3389,
            vnc_port: 5900,
            auth_method: AuthMethod::Password,
            clipboard_sharing: false,
            resolution_limit: ResolutionLimit::Native,
            connection_history: Vec::new(),
            firewall_rule_active: false,
        }
    }
}

impl RemoteDesktopConfig {
    /// Toggle the remote desktop server on/off.
    /// When enabling, auto-creates firewall rule; when disabling, removes it.
    pub fn toggle_enabled(&mut self) {
        self.enabled = !self.enabled;
        self.firewall_rule_active = self.enabled;
    }

    /// Toggle clipboard sharing on/off.
    pub fn toggle_clipboard_sharing(&mut self) {
        self.clipboard_sharing = !self.clipboard_sharing;
    }

    /// Set the authentication method.
    pub fn set_auth_method(&mut self, method: AuthMethod) {
        self.auth_method = method;
    }

    /// Set the resolution limit.
    pub fn set_resolution_limit(&mut self, limit: ResolutionLimit) {
        self.resolution_limit = limit;
    }

    /// Add a connection record to history (inserted at front = most recent).
    pub fn add_connection(&mut self, record: ConnectionRecord) {
        self.connection_history.insert(0, record);
    }

    /// Clear all connection history.
    pub fn clear_history(&mut self) {
        self.connection_history.clear();
    }

    /// Copy the RDP port to clipboard (returns the string to copy).
    pub fn rdp_port_string(&self) -> String {
        self.rdp_port.to_string()
    }

    /// Copy the VNC port to clipboard (returns the string to copy).
    pub fn vnc_port_string(&self) -> String {
        self.vnc_port.to_string()
    }
}

// Thread-local config for headless testing and runtime access.
thread_local! {
    static CONFIG: std::cell::RefCell<RemoteDesktopConfig> =
        std::cell::RefCell::new(RemoteDesktopConfig::default());
}

/// Get a clone of the current remote desktop config.
pub fn config() -> RemoteDesktopConfig {
    CONFIG.with(|c| c.borrow().clone())
}

/// Replace the current remote desktop config.
pub fn set_config(cfg: RemoteDesktopConfig) {
    CONFIG.with(|c| *c.borrow_mut() = cfg);
}

// ---------------------------------------------------------------------------
// Drawing constants
// ---------------------------------------------------------------------------

const SECTION_GAP: i32 = 24;
const ROW_H: i32 = 36;
const LABEL_X_OFFSET: i32 = 32;
const INDENT: i32 = 48;
const COPY_BTN_W: i32 = 48;
const PORT_FIELD_W: i32 = 80;

// ---------------------------------------------------------------------------
// Draw function
// ---------------------------------------------------------------------------

/// BL4726: the standard toolkit switch for a boolean setting (both themes).
fn draw_pill_switch(buf: &mut Renderer, theme: &Theme, px: i32, py: i32, on: bool) {
    sankasi_toolkit::controls::draw_switch(buf, theme, px, py, if on { 1.0 } else { 0.0 }, false);
}

/// Draw the Remote Desktop pane content.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, _w: u32) {
    let cfg = config();
    let mut cy = y + 8;
    let text_primary = theme.token("text_primary").unwrap_or([230, 232, 236]);
    let text_secondary = theme.token("text_secondary").unwrap_or([160, 165, 175]);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let _muted = theme.token("text_secondary").unwrap_or([80, 85, 95]);
    let panel = theme.token("panel").unwrap_or([40, 43, 50]);

    // --- Section: Enable toggle ---
    // BL4726: real standard switch instead of the square colour patch.
    draw_pill_switch(buf, theme, x + 8, cy + 2, cfg.enabled);
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + LABEL_X_OFFSET, cy + 6, "Enable Remote Desktop", text_primary,
    );
    cy += ROW_H;

    // Firewall status indicator
    if cfg.firewall_rule_active {
        sankasi_toolkit::text::draw_text_top(
            buf, font, x + LABEL_X_OFFSET, cy + 6,
            "✓ Firewall rule active", accent,
        );
    } else {
        sankasi_toolkit::text::draw_text_top(
            buf, font, x + LABEL_X_OFFSET, cy + 6,
            "Firewall rule inactive", text_secondary,
        );
    }
    cy += ROW_H;

    if !cfg.enabled {
        sankasi_toolkit::text::draw_text_top(
            buf, font, x + LABEL_X_OFFSET, cy + 6,
            "Remote desktop is off. Enable it to allow RDP/VNC connections.",
            text_secondary,
        );
        return;
    }

    // --- Section: Port display (read-only with copy button) ---
    cy += SECTION_GAP / 2;
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + 8, cy + 6, "Ports", text_primary,
    );
    cy += ROW_H;

    // RDP port row
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + INDENT, cy + 6, "RDP:", text_secondary,
    );
    // Read-only port field background
    buf.fill_rect(x + INDENT + 40, cy + 2, PORT_FIELD_W as u32, (ROW_H - 4) as u32, panel);
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + INDENT + 48, cy + 6, &cfg.rdp_port_string(), text_primary,
    );
    // Copy button
    buf.fill_rect(
        x + INDENT + 40 + PORT_FIELD_W + 8, cy + 4,
        COPY_BTN_W as u32, (ROW_H - 8) as u32, accent,
    );
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + INDENT + 40 + PORT_FIELD_W + 14, cy + 6, "Copy", [255, 255, 255],
    );
    cy += ROW_H;

    // VNC port row
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + INDENT, cy + 6, "VNC:", text_secondary,
    );
    buf.fill_rect(x + INDENT + 40, cy + 2, PORT_FIELD_W as u32, (ROW_H - 4) as u32, panel);
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + INDENT + 48, cy + 6, &cfg.vnc_port_string(), text_primary,
    );
    buf.fill_rect(
        x + INDENT + 40 + PORT_FIELD_W + 8, cy + 4,
        COPY_BTN_W as u32, (ROW_H - 8) as u32, accent,
    );
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + INDENT + 40 + PORT_FIELD_W + 14, cy + 6, "Copy", [255, 255, 255],
    );
    cy += ROW_H;

    // --- Section: Authentication method ---
    cy += SECTION_GAP / 2;
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + 8, cy + 6, "Authentication", text_primary,
    );
    cy += ROW_H;
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + INDENT, cy + 6, "Method:", text_secondary,
    );
    // Dropdown indicator
    buf.fill_rect(x + INDENT + 60, cy + 2, 120, (ROW_H - 4) as u32, panel);
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + INDENT + 68, cy + 6, cfg.auth_method.label(), text_primary,
    );
    // Dropdown arrow indicator
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + INDENT + 160, cy + 6, "▾", text_secondary,
    );
    cy += ROW_H;

    // --- Section: Clipboard sharing toggle ---
    cy += SECTION_GAP / 2;
    draw_pill_switch(buf, theme, x + 8, cy + 2, cfg.clipboard_sharing); // BL4726
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + LABEL_X_OFFSET, cy + 6, "Clipboard Sharing", text_primary,
    );
    cy += ROW_H;

    // --- Section: Resolution limit ---
    cy += SECTION_GAP / 2;
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + 8, cy + 6, "Resolution Limit", text_primary,
    );
    cy += ROW_H;
    buf.fill_rect(x + INDENT, cy + 2, 140, (ROW_H - 4) as u32, panel);
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + INDENT + 8, cy + 6, cfg.resolution_limit.label(), text_primary,
    );
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + INDENT + 120, cy + 6, "▾", text_secondary,
    );
    cy += ROW_H;

    // --- Section: Connection history ---
    cy += SECTION_GAP;
    sankasi_toolkit::text::draw_text_top(
        buf, font, x + 8, cy + 6, "Connection History", text_primary,
    );
    cy += ROW_H;

    if cfg.connection_history.is_empty() {
        sankasi_toolkit::text::draw_text_top(
            buf, font, x + INDENT, cy + 6,
            "No connections recorded.", text_secondary,
        );
    } else {
        // Column headers
        sankasi_toolkit::text::draw_text_top(
            buf, font, x + INDENT, cy + 6, "IP Address", text_secondary,
        );
        sankasi_toolkit::text::draw_text_top(
            buf, font, x + INDENT + 140, cy + 6, "Time", text_secondary,
        );
        sankasi_toolkit::text::draw_text_top(
            buf, font, x + INDENT + 300, cy + 6, "Duration", text_secondary,
        );
        cy += ROW_H / 2 + 8;

        for record in &cfg.connection_history {
            sankasi_toolkit::text::draw_text_top(
                buf, font, x + INDENT, cy + 6, &record.ip, text_primary,
            );
            sankasi_toolkit::text::draw_text_top(
                buf, font, x + INDENT + 140, cy + 6, &record.formatted_time(), text_secondary,
            );
            sankasi_toolkit::text::draw_text_top(
                buf, font, x + INDENT + 300, cy + 6, &record.formatted_duration(), text_secondary,
            );
            cy += ROW_H / 2 + 8;
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2737_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn reset_config() {
        set_config(RemoteDesktopConfig::default());
    }

    #[test]
    fn bl2737_default_config_has_correct_ports_and_auth() {
        reset_config();
        let cfg = config();
        assert_eq!(cfg.rdp_port, 3389, "BL2737: default RDP port must be 3389");
        assert_eq!(cfg.vnc_port, 5900, "BL2737: default VNC port must be 5900");
        assert_eq!(cfg.auth_method, AuthMethod::Password);
        assert!(!cfg.enabled);
        assert!(!cfg.clipboard_sharing);
        assert!(!cfg.firewall_rule_active);
        assert!(cfg.connection_history.is_empty());
        reset_config();
    }

    #[test]
    fn bl2737_enable_toggle_activates_firewall_rule() {
        reset_config();
        let mut cfg = config();
        assert!(!cfg.firewall_rule_active);

        cfg.toggle_enabled();
        assert!(cfg.enabled, "BL2737: enable toggle must turn on remote desktop");
        assert!(cfg.firewall_rule_active, "BL2737: enabling must auto-create firewall rule");

        cfg.toggle_enabled();
        assert!(!cfg.enabled);
        assert!(!cfg.firewall_rule_active, "BL2737: disabling must remove firewall rule");
        reset_config();
    }

    #[test]
    fn bl2737_auth_method_dropdown_cycles_all_options() {
        reset_config();
        let mut cfg = config();

        cfg.set_auth_method(AuthMethod::SshKey);
        assert_eq!(cfg.auth_method, AuthMethod::SshKey);
        assert_eq!(cfg.auth_method.label(), "SSH Key");

        cfg.set_auth_method(AuthMethod::Certificate);
        assert_eq!(cfg.auth_method, AuthMethod::Certificate);
        assert_eq!(cfg.auth_method.label(), "Certificate");

        cfg.set_auth_method(AuthMethod::Password);
        assert_eq!(cfg.auth_method, AuthMethod::Password);

        assert_eq!(AuthMethod::all().len(), 3, "BL2737: must have exactly 3 auth methods");
        reset_config();
    }

    #[test]
    fn bl2737_clipboard_sharing_toggle() {
        reset_config();
        let mut cfg = config();
        assert!(!cfg.clipboard_sharing);

        cfg.toggle_clipboard_sharing();
        assert!(cfg.clipboard_sharing, "BL2737: clipboard sharing must toggle on");

        cfg.toggle_clipboard_sharing();
        assert!(!cfg.clipboard_sharing, "BL2737: clipboard sharing must toggle off");
        reset_config();
    }

    #[test]
    fn bl2737_resolution_limit_dropdown() {
        reset_config();
        let mut cfg = config();
        assert_eq!(cfg.resolution_limit, ResolutionLimit::Native);

        cfg.set_resolution_limit(ResolutionLimit::FullHd);
        assert_eq!(cfg.resolution_limit.label(), "1920×1080");

        cfg.set_resolution_limit(ResolutionLimit::Hd);
        assert_eq!(cfg.resolution_limit.label(), "1280×720");

        assert_eq!(ResolutionLimit::all().len(), 4, "BL2737: must have exactly 4 resolution limits");
        reset_config();
    }

    #[test]
    fn bl2737_connection_history_add_and_format() {
        reset_config();
        let mut cfg = config();
        assert!(cfg.connection_history.is_empty());

        cfg.add_connection(ConnectionRecord {
            ip: "10.10.1.100".into(),
            timestamp_secs: 1700000000,
            duration_secs: 3661, // 1h 1m 1s
        });
        cfg.add_connection(ConnectionRecord {
            ip: "10.0.0.5".into(),
            timestamp_secs: 1700100000,
            duration_secs: 125, // 2m 5s
        });

        assert_eq!(cfg.connection_history.len(), 2);
        // Most recent first
        assert_eq!(cfg.connection_history[0].ip, "10.0.0.5");
        assert_eq!(cfg.connection_history[1].ip, "10.10.1.100");

        // Duration formatting
        assert_eq!(cfg.connection_history[0].formatted_duration(), "2m 5s");
        assert_eq!(cfg.connection_history[1].formatted_duration(), "1h 1m");

        // Time formatting produces non-empty string
        assert!(!cfg.connection_history[0].formatted_time().is_empty());

        reset_config();
    }

    #[test]
    fn bl2737_clear_history_removes_all_records() {
        reset_config();
        let mut cfg = config();
        cfg.add_connection(ConnectionRecord {
            ip: "1.2.3.4".into(),
            timestamp_secs: 1700000000,
            duration_secs: 60,
        });
        assert_eq!(cfg.connection_history.len(), 1);

        cfg.clear_history();
        assert!(cfg.connection_history.is_empty(), "BL2737: clear_history must remove all records");
        reset_config();
    }

    #[test]
    fn bl2737_port_strings_for_copy_button() {
        reset_config();
        let cfg = config();
        assert_eq!(cfg.rdp_port_string(), "3389", "BL2737: RDP port copy string");
        assert_eq!(cfg.vnc_port_string(), "5900", "BL2737: VNC port copy string");
        reset_config();
    }

    #[test]
    fn bl2737_draw_enabled_renders_all_sections() {
        reset_config();
        let mut cfg = RemoteDesktopConfig {
            enabled: true,
            firewall_rule_active: true,
            auth_method: AuthMethod::SshKey,
            clipboard_sharing: true,
            resolution_limit: ResolutionLimit::FullHd,
            ..Default::default()
        };
        cfg.add_connection(ConnectionRecord {
            ip: "10.10.1.50".into(),
            timestamp_secs: 1700000000,
            duration_secs: 1800,
        });
        set_config(cfg);

        let (w, h) = (700u32, 600u32);
        let mut buf = Renderer::new(w, h);
        let theme = Theme::dark();
        let bg = theme.token("bg").unwrap_or([26, 29, 35]);
        buf.clear(bg);
        let mut font = FontCache::new(13.0);
        draw(&mut buf, &theme, &mut font, 0, 0, w);

        let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let mut drawn = 0u32;
        for p in buf.pixels() {
            if *p != bg_packed {
                drawn += 1;
            }
        }
        assert!(
            drawn > 200,
            "BL2737: enabled pane with all sections must render significant content, got {} drawn pixels",
            drawn
        );
        reset_config();
    }

    #[test]
    fn bl2737_draw_disabled_shows_minimal_content() {
        reset_config();
        set_config(RemoteDesktopConfig {
            enabled: false,
            ..Default::default()
        });

        let (w, h) = (700u32, 600u32);
        let mut buf = Renderer::new(w, h);
        let theme = Theme::dark();
        let bg = theme.token("bg").unwrap_or([26, 29, 35]);
        buf.clear(bg);
        let mut font = FontCache::new(13.0);
        draw(&mut buf, &theme, &mut font, 0, 0, w);

        let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let mut drawn = 0u32;
        for p in buf.pixels() {
            if *p != bg_packed {
                drawn += 1;
            }
        }
        assert!(
            drawn > 10 && drawn < 5000,
            "BL2737: disabled pane must render minimal content, got {} drawn pixels",
            drawn
        );
        reset_config();
    }

    #[test]
    fn bl2737_draw_empty_history_shows_no_connections_message() {
        reset_config();
        set_config(RemoteDesktopConfig {
            enabled: true,
            firewall_rule_active: true,
            connection_history: Vec::new(),
            ..Default::default()
        });

        let (w, h) = (700u32, 600u32);
        let mut buf = Renderer::new(w, h);
        let theme = Theme::dark();
        let bg = theme.token("bg").unwrap_or([26, 29, 35]);
        buf.clear(bg);
        let mut font = FontCache::new(13.0);
        draw(&mut buf, &theme, &mut font, 0, 0, w);

        // Should still render (toggle, ports, auth, etc.) even with empty history.
        let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let mut drawn = 0u32;
        for p in buf.pixels() {
            if *p != bg_packed {
                drawn += 1;
            }
        }
        assert!(
            drawn > 100,
            "BL2737: enabled pane with empty history must still render controls, got {} drawn pixels",
            drawn
        );
        reset_config();
    }
}