//! Inline Wi-Fi credentials; secrets never appear in hit maps or debug output.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::cell::RefCell;
#[derive(Default)]
struct Editor {
    ssid: Option<String>,
    password: String,
    error: Option<String>,
}
thread_local! { static EDITOR: RefCell<Editor> = RefCell::new(Editor::default()); }
pub fn begin(ssid: &str) {
    EDITOR.with(|e| {
        *e.borrow_mut() = Editor {
            ssid: Some(ssid.into()),
            ..Default::default()
        }
    });
}
pub fn cancel() {
    EDITOR.with(|e| *e.borrow_mut() = Editor::default());
}
pub fn display() -> Option<(String, String, Option<String>)> {
    EDITOR.with(|e| {
        let e = e.borrow();
        Some((
            e.ssid.clone()?,
            "•".repeat(e.password.chars().count()),
            e.error.clone(),
        ))
    })
}
pub fn typing(ch: char) -> bool {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        if e.ssid.is_none() {
            return false;
        }
        if !ch.is_control() && e.password.len() < 256 {
            e.password.push(ch);
            e.error = None;
        }
        true
    })
}
pub fn submit() -> Result<String, String> {
    let (ssid, password) = EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        (e.ssid.clone(), std::mem::take(&mut e.password))
    });
    let ssid = ssid.ok_or("Choose a network first")?;
    match super::connect_wifi(&ssid, &password) {
        Ok(()) => {
            cancel();
            Ok(format!("Connecting to {ssid}…"))
        }
        Err(error) => {
            let error = error.to_string();
            EDITOR.with(|e| e.borrow_mut().error = Some(error.clone()));
            Err(error)
        }
    }
}
pub fn key(code: u32) -> bool {
    if !EDITOR.with(|e| e.borrow().ssid.is_some()) {
        return false;
    }
    match code {
        1 => cancel(),
        14 => EDITOR.with(|e| {
            e.borrow_mut().password.pop();
        }),
        28 => {
            let _ = submit();
        }
        _ => {}
    }
    true
}

// ---------------------------------------------------------------------------
// BL3097: Hidden Network modal dialog — SSID field, security dropdown,
// password visibility toggle, Connect button enablement, backdrop, motion
// ---------------------------------------------------------------------------

/// BL3097: Dialog width in logical pixels.
pub const HIDDEN_NETWORK_DIALOG_W: u32 = 400;

/// BL3097: Dialog height in logical pixels.
pub const HIDDEN_NETWORK_DIALOG_H: u32 = 280;

/// BL3097: Dialog corner radius — md token (10 px per look-and-feel.md §5).
pub const HIDDEN_NETWORK_DIALOG_RADIUS: u32 = 10;

/// BL3097: Backdrop opacity for surface_glass token per depth-text-glass-rev1.md §2.1.
pub const HIDDEN_NETWORK_BACKDROP_OPACITY: f64 = 0.68;

/// BL3097: Dialog enter animation duration — slow token (360 ms) per look-and-feel.md §9.
pub const HIDDEN_NETWORK_ENTER_MS: u64 = 360;

/// BL3097: Wi-Fi security type for the hidden network dialog dropdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::upper_case_acronyms)] // BL5276: WEP is a standard protocol name, not an internal acronym
pub enum WifiSecurity {
    None,
    WEP,
    WPA2,
    WPA3,
}

impl WifiSecurity {
    /// All security options in display order for the dropdown.
    pub const ALL: [WifiSecurity; 4] = [
        WifiSecurity::None,
        WifiSecurity::WEP,
        WifiSecurity::WPA2,
        WifiSecurity::WPA3,
    ];

    /// Display label for the security dropdown.
    pub fn label(&self) -> &'static str {
        match self {
            WifiSecurity::None => "None",
            WifiSecurity::WEP => "WEP",
            WifiSecurity::WPA2 => "WPA2",
            WifiSecurity::WPA3 => "WPA3",
        }
    }

    /// Whether this security type requires a password.
    pub fn requires_password(&self) -> bool {
        !matches!(self, WifiSecurity::None)
    }
}

/// BL3097: Password field visibility state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordVisibility {
    Hidden,
    Visible,
}

impl PasswordVisibility {
    /// Toggle between hidden and visible.
    pub fn toggle(self) -> Self {
        match self {
            PasswordVisibility::Hidden => PasswordVisibility::Visible,
            PasswordVisibility::Visible => PasswordVisibility::Hidden,
        }
    }

    /// Whether the password is currently visible as plain text.
    pub fn is_visible(self) -> bool {
        matches!(self, PasswordVisibility::Visible)
    }
}

/// BL3097: State of the hidden network dialog.
#[derive(Debug, Clone)]
pub struct HiddenNetworkDialog {
    /// The SSID being entered (empty until user types).
    pub ssid: String,
    /// Selected security type.
    pub security: WifiSecurity,
    /// Password (only relevant when security != None).
    pub password: String,
    /// Whether the password is shown in plain text.
    pub password_visibility: PasswordVisibility,
    /// Whether the dialog is currently open.
    pub open: bool,
    /// Elapsed ms since dialog opened (for enter animation).
    pub enter_elapsed_ms: u64,
}

impl HiddenNetworkDialog {
    /// Create a new closed hidden network dialog with defaults.
    pub fn new() -> Self {
        Self {
            ssid: String::new(),
            security: WifiSecurity::WPA2,
            password: String::new(),
            password_visibility: PasswordVisibility::Hidden,
            open: false,
            enter_elapsed_ms: 0,
        }
    }

    /// Open the dialog, resetting fields to defaults.
    pub fn open_dialog(&mut self) {
        self.ssid.clear();
        self.security = WifiSecurity::WPA2;
        self.password.clear();
        self.password_visibility = PasswordVisibility::Hidden;
        self.open = true;
        self.enter_elapsed_ms = 0;
    }

    /// Close the dialog.
    pub fn close(&mut self) {
        self.open = false;
    }

    /// Whether the Connect button should be enabled.
    /// Enabled only when SSID is non-empty (and password is non-empty if required).
    pub fn connect_enabled(&self) -> bool {
        if self.ssid.trim().is_empty() {
            return false;
        }
        if self.security.requires_password() && self.password.is_empty() {
            return false;
        }
        true
    }

    /// Advance the enter animation by `dt_ms`. Returns whether animation is still active.
    pub fn tick_enter(&mut self, dt_ms: u64) -> bool {
        if !self.open {
            return false;
        }
        self.enter_elapsed_ms += dt_ms;
        self.enter_elapsed_ms < HIDDEN_NETWORK_ENTER_MS
    }

    /// Enter animation progress (0.0 → 1.0).
    pub fn enter_progress(&self) -> f64 {
        (self.enter_elapsed_ms as f64 / HIDDEN_NETWORK_ENTER_MS as f64).clamp(0.0, 1.0)
    }

    /// Whether the enter animation is still active.
    pub fn enter_animating(&self) -> bool {
        self.open && self.enter_elapsed_ms < HIDDEN_NETWORK_ENTER_MS
    }

    /// Display text for the password field (masked or plain depending on visibility).
    pub fn password_display(&self) -> String {
        if self.password_visibility.is_visible() {
            self.password.clone()
        } else {
            "•".repeat(self.password.chars().count())
        }
    }
}

#[cfg(test)]
mod bl3097_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3097_dialog_dimensions_are_400x280() {
        assert_eq!(HIDDEN_NETWORK_DIALOG_W, 400, "BL3097: dialog width must be 400 px");
        assert_eq!(HIDDEN_NETWORK_DIALOG_H, 280, "BL3097: dialog height must be 280 px");
    }

    #[test]
    fn bl3097_dialog_radius_is_md() {
        assert_eq!(HIDDEN_NETWORK_DIALOG_RADIUS, 10, "BL3097: radius must be md (10 px)");
    }

    #[test]
    fn bl3097_backdrop_opacity_is_068() {
        assert!((HIDDEN_NETWORK_BACKDROP_OPACITY - 0.68).abs() < 0.001,
            "BL3097: backdrop must use surface_glass 0.68 opacity");
    }

    #[test]
    fn bl3097_enter_animation_is_slow_token() {
        assert_eq!(HIDDEN_NETWORK_ENTER_MS, 360,
            "BL3097: dialog enter must use slow token (360 ms)");
    }

    // -- WifiSecurity -----------------------------------------------------

    #[test]
    fn bl3097_security_all_has_four_variants() {
        assert_eq!(WifiSecurity::ALL.len(), 4);
    }

    #[test]
    fn bl3097_security_labels() {
        assert_eq!(WifiSecurity::None.label(), "None");
        assert_eq!(WifiSecurity::WEP.label(), "WEP");
        assert_eq!(WifiSecurity::WPA2.label(), "WPA2");
        assert_eq!(WifiSecurity::WPA3.label(), "WPA3");
    }

    #[test]
    fn bl3097_security_none_does_not_require_password() {
        assert!(!WifiSecurity::None.requires_password());
    }

    #[test]
    fn bl3097_security_wep_wpa2_wpa3_require_password() {
        assert!(WifiSecurity::WEP.requires_password());
        assert!(WifiSecurity::WPA2.requires_password());
        assert!(WifiSecurity::WPA3.requires_password());
    }

    // -- PasswordVisibility -----------------------------------------------

    #[test]
    fn bl3097_password_visibility_toggle() {
        let v = PasswordVisibility::Hidden;
        assert_eq!(v.toggle(), PasswordVisibility::Visible);
        assert_eq!(v.toggle().toggle(), PasswordVisibility::Hidden);
    }

    #[test]
    fn bl3097_password_visibility_is_visible() {
        assert!(!PasswordVisibility::Hidden.is_visible());
        assert!(PasswordVisibility::Visible.is_visible());
    }

    // -- HiddenNetworkDialog ----------------------------------------------

    #[test]
    fn bl3097_dialog_starts_closed() {
        let d = HiddenNetworkDialog::new();
        assert!(!d.open);
        assert!(d.ssid.is_empty());
        assert_eq!(d.security, WifiSecurity::WPA2);
        assert_eq!(d.password_visibility, PasswordVisibility::Hidden);
    }

    #[test]
    fn bl3097_open_dialog_resets_fields() {
        let mut d = HiddenNetworkDialog::new();
        d.ssid = "OldSSID".to_string();
        d.password = "old_pass".to_string();
        d.security = WifiSecurity::WEP;
        d.open_dialog();
        assert!(d.open);
        assert!(d.ssid.is_empty());
        assert!(d.password.is_empty());
        assert_eq!(d.security, WifiSecurity::WPA2);
        assert_eq!(d.enter_elapsed_ms, 0);
    }

    #[test]
    fn bl3097_close_dialog() {
        let mut d = HiddenNetworkDialog::new();
        d.open_dialog();
        d.close();
        assert!(!d.open);
    }

    // -- Connect button enablement ----------------------------------------

    #[test]
    fn bl3097_connect_disabled_when_ssid_empty() {
        let d = HiddenNetworkDialog::new();
        assert!(!d.connect_enabled(), "BL3097: Connect must be disabled when SSID is empty");
    }

    #[test]
    fn bl3097_connect_disabled_when_ssid_whitespace_only() {
        let mut d = HiddenNetworkDialog::new();
        d.ssid = "   ".to_string();
        assert!(!d.connect_enabled(), "BL3097: whitespace-only SSID must disable Connect");
    }

    #[test]
    fn bl3097_connect_disabled_when_password_required_but_empty() {
        let mut d = HiddenNetworkDialog::new();
        d.ssid = "MyHiddenNet".to_string();
        d.security = WifiSecurity::WPA2;
        d.password.clear();
        assert!(!d.connect_enabled(),
            "BL3097: Connect must be disabled when WPA2 password is empty");
    }

    #[test]
    fn bl3097_connect_enabled_with_ssid_and_no_security() {
        let mut d = HiddenNetworkDialog::new();
        d.ssid = "OpenNet".to_string();
        d.security = WifiSecurity::None;
        assert!(d.connect_enabled(),
            "BL3097: Connect must be enabled for open network with SSID");
    }

    #[test]
    fn bl3097_connect_enabled_with_ssid_and_password() {
        let mut d = HiddenNetworkDialog::new();
        d.ssid = "SecureNet".to_string();
        d.security = WifiSecurity::WPA3;
        d.password = "secret123".to_string();
        assert!(d.connect_enabled(),
            "BL3097: Connect must be enabled with SSID + password for secured network");
    }

    // -- Password display -------------------------------------------------

    #[test]
    fn bl3097_password_display_hidden_masks() {
        let mut d = HiddenNetworkDialog::new();
        d.password = "abc".to_string();
        d.password_visibility = PasswordVisibility::Hidden;
        assert_eq!(d.password_display(), "•••");
    }

    #[test]
    fn bl3097_password_display_visible_shows_plain() {
        let mut d = HiddenNetworkDialog::new();
        d.password = "abc".to_string();
        d.password_visibility = PasswordVisibility::Visible;
        assert_eq!(d.password_display(), "abc");
    }

    // -- Enter animation --------------------------------------------------

    #[test]
    fn bl3097_enter_animation_progress_at_boundaries() {
        let mut d = HiddenNetworkDialog::new();
        d.open_dialog();
        assert!((d.enter_progress() - 0.0).abs() < 0.001);
        d.enter_elapsed_ms = 360;
        assert!((d.enter_progress() - 1.0).abs() < 0.001);
    }

    #[test]
    fn bl3097_enter_animation_active_during_360ms() {
        let mut d = HiddenNetworkDialog::new();
        d.open_dialog();
        assert!(d.enter_animating());
        assert!(d.tick_enter(180));
        assert!(d.enter_animating());
    }

    #[test]
    fn bl3097_enter_animation_completes_at_360ms() {
        let mut d = HiddenNetworkDialog::new();
        d.open_dialog();
        assert!(!d.tick_enter(360), "BL3097: animation must complete at exactly 360 ms");
        assert!(!d.enter_animating());
    }

    #[test]
    fn bl3097_tick_returns_false_when_closed() {
        let mut d = HiddenNetworkDialog::new();
        assert!(!d.tick_enter(16), "BL3097: tick must return false when dialog is closed");
    }
}
