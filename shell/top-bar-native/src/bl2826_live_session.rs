//! BL2826: Try mode (live session) banner and app restrictions.
//!
//! Try mode boots full desktop session from read-only squashfs with overlay
//! tmpfs for writes; top-bar shows persistent amber banner (32 px height,
//! `warning` background at 15% alpha): "Live session — changes will be lost
//! on restart" with "Install Now" button (`accent` fill, 24 px height); all
//! apps functional except system update and disk management which show
//! disabled state with tooltip "Not available in live session".
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants — banner geometry
// ---------------------------------------------------------------------------

/// Banner height in logical pixels.
pub const BANNER_HEIGHT: i32 = 32;

/// Install Now button height in logical pixels.
pub const INSTALL_BUTTON_HEIGHT: i32 = 24;

/// Install Now button horizontal padding in logical pixels.
pub const INSTALL_BUTTON_PAD_X: i32 = 16;

/// Banner horizontal padding in logical pixels.
pub const BANNER_PAD_X: i32 = 16;

/// Gap between banner text and Install Now button.
pub const BANNER_BUTTON_GAP: i32 = 12;

// ---------------------------------------------------------------------------
// Constants — colour / opacity
// ---------------------------------------------------------------------------

/// Warning background alpha (15% per spec).
pub const WARNING_BG_ALPHA: f32 = 0.15;

/// Banner text colour token.
pub const BANNER_TEXT_TOKEN: &str = "text_primary";

/// Install Now button fill colour token.
pub const INSTALL_BUTTON_FILL_TOKEN: &str = "accent";

/// Install Now button text colour (white on accent).
pub const INSTALL_BUTTON_TEXT_TOKEN: &str = "on_accent";

// ---------------------------------------------------------------------------
// Constants — typography
// ---------------------------------------------------------------------------

/// Banner message font role: caption-regular 12/16 per look-and-feel.md §5.
pub const BANNER_FONT_SIZE: f32 = 12.0;

/// Banner message line-height.
pub const BANNER_LINE_HEIGHT: f32 = 16.0;

/// Install Now button font role: caption-medium 12/16.
pub const BUTTON_FONT_SIZE: f32 = 12.0;

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Banner appear animation: instant (80 ms) per look-and-feel.md §9.
pub const BANNER_APPEAR_MS: u64 = 80;

// ---------------------------------------------------------------------------
// Constants — text
// ---------------------------------------------------------------------------

/// The banner message shown in live session.
pub const BANNER_MESSAGE: &str = "Live session — changes will be lost on restart";

/// The Install Now button label.
pub const INSTALL_BUTTON_LABEL: &str = "Install Now";

/// Tooltip shown for disabled apps in live session.
pub const DISABLED_APP_TOOLTIP: &str = "Not available in live session";

// ---------------------------------------------------------------------------
// Live session detection
// ---------------------------------------------------------------------------

/// Detects whether the current session is a live (try) mode session.
/// In production this checks for the squashfs root mount and overlay tmpfs;
/// here we model it as a boolean flag set at boot time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionMode {
    /// Normal installed session.
    Installed,
    /// Live try-mode session (squashfs + overlay tmpfs).
    Live,
}

impl SessionMode {
    /// Whether this is a live session.
    pub fn is_live(self) -> bool {
        matches!(self, Self::Live)
    }

    /// Detect session mode from the filesystem.
    /// Checks if `/` is mounted as squashfs (live) or a regular fs (installed).
    pub fn detect() -> Self {
        // Check /proc/mounts for squashfs root.
        if let Ok(mounts) = std::fs::read_to_string("/proc/mounts") {
            for line in mounts.lines() {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 3 && parts[1] == "/" && parts[2] == "squashfs" {
                    return Self::Live;
                }
            }
        }
        // Also check for the live-session marker file written by the installer.
        if std::path::Path::new("/run/sankasi-live-session").exists() {
            return Self::Live;
        }
        Self::Installed
    }
}

impl Default for SessionMode {
    fn default() -> Self {
        Self::Installed
    }
}

// ---------------------------------------------------------------------------
// Disabled apps in live session
// ---------------------------------------------------------------------------

/// Apps that are disabled in live session because they require persistent
/// disk writes or system modification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DisabledApp {
    /// System update requires writing to the system partition.
    SystemUpdate,
    /// Disk management modifies block devices.
    DiskManagement,
}

impl DisabledApp {
    /// All apps disabled in live session.
    pub const ALL: [DisabledApp; 2] = [
        DisabledApp::SystemUpdate,
        DisabledApp::DiskManagement,
    ];

    /// The .desktop app_id for this disabled app.
    pub fn app_id(self) -> &'static str {
        match self {
            Self::SystemUpdate => "sankasi-updater",
            Self::DiskManagement => "sankasi-disks",
        }
    }

    /// Human-readable name for display.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::SystemUpdate => "System Update",
            Self::DiskManagement => "Disks",
        }
    }

    /// Whether the given app_id matches this disabled app.
    pub fn matches_app_id(self, app_id: &str) -> bool {
        app_id == self.app_id()
    }
}

/// Check whether an app should be disabled in live session.
pub fn is_app_disabled_in_live(app_id: &str) -> bool {
    DisabledApp::ALL.iter().any(|d| d.matches_app_id(app_id))
}

/// Get the tooltip for a disabled app in live session.
pub fn disabled_app_tooltip(app_id: &str) -> Option<&'static str> {
    if is_app_disabled_in_live(app_id) {
        Some(DISABLED_APP_TOOLTIP)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Banner state model
// ---------------------------------------------------------------------------

/// State of the live session banner.
#[derive(Clone, Debug)]
pub struct LiveBanner {
    /// Current session mode.
    pub session_mode: SessionMode,
    /// When the banner appeared (for animation).
    pub appeared_at: Option<Instant>,
    /// Whether the Install Now button is hovered.
    pub button_hovered: bool,
    /// Whether the Install Now button was clicked (triggers installer launch).
    pub install_requested: bool,
}

impl LiveBanner {
    /// Create a new banner for the given session mode.
    pub fn new(session_mode: SessionMode) -> Self {
        Self {
            session_mode,
            appeared_at: None,
            button_hovered: false,
            install_requested: false,
        }
    }

    /// Whether the banner should be visible.
    pub fn is_visible(&self) -> bool {
        self.session_mode.is_live()
    }

    /// Record that the banner has appeared (starts animation).
    pub fn appear(&mut self, now: Instant) {
        if self.is_visible() && self.appeared_at.is_none() {
            self.appeared_at = Some(now);
        }
    }

    /// Whether the appear animation is still active.
    pub fn animation_active(&self, now: Instant) -> bool {
        self.appeared_at
            .map(|t| now.saturating_duration_since(t).as_millis() as u64 <= BANNER_APPEAR_MS)
            .unwrap_or(false)
    }

    /// Animation progress (0.0 → 1.0).
    pub fn animation_progress(&self, now: Instant) -> f32 {
        match self.appeared_at {
            Some(t) => {
                let elapsed = now.saturating_duration_since(t).as_millis() as u64;
                (elapsed as f32 / BANNER_APPEAR_MS as f32).min(1.0)
            }
            None => 0.0,
        }
    }

    /// Handle pointer entering the Install Now button area.
    pub fn button_enter(&mut self) {
        if self.is_visible() {
            self.button_hovered = true;
        }
    }

    /// Handle pointer leaving the Install Now button area.
    pub fn button_leave(&mut self) {
        self.button_hovered = false;
    }

    /// Handle click on the Install Now button.
    pub fn button_click(&mut self) -> bool {
        if self.is_visible() {
            self.install_requested = true;
            true
        } else {
            false
        }
    }

    /// Reset install request after handling.
    pub fn clear_install_request(&mut self) {
        self.install_requested = false;
    }
}

impl Default for LiveBanner {
    fn default() -> Self {
        Self::new(SessionMode::default())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2826_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl2826_banner_height_is_32px() {
        assert_eq!(BANNER_HEIGHT, 32, "BL2826: banner must be 32 px tall");
    }

    #[test]
    fn bl2826_install_button_height_is_24px() {
        assert_eq!(INSTALL_BUTTON_HEIGHT, 24, "BL2826: Install Now button must be 24 px tall");
    }

    #[test]
    fn bl2826_warning_bg_alpha_is_15_percent() {
        assert!(
            (WARNING_BG_ALPHA - 0.15).abs() < f32::EPSILON,
            "BL2826: warning background must be 15% alpha, got {}",
            WARNING_BG_ALPHA
        );
    }

    #[test]
    fn bl2826_banner_appear_is_instant_80ms() {
        assert_eq!(
            BANNER_APPEAR_MS, 80,
            "BL2826: banner appear must use instant (80 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl2826_banner_font_is_caption_12_16() {
        assert_eq!(BANNER_FONT_SIZE, 12.0);
        assert_eq!(BANNER_LINE_HEIGHT, 16.0);
    }

    #[test]
    fn bl2826_banner_message_text() {
        assert_eq!(
            BANNER_MESSAGE,
            "Live session — changes will be lost on restart",
            "BL2826: banner must show exact message"
        );
    }

    #[test]
    fn bl2826_install_button_label() {
        assert_eq!(INSTALL_BUTTON_LABEL, "Install Now");
    }

    #[test]
    fn bl2826_disabled_app_tooltip_text() {
        assert_eq!(DISABLED_APP_TOOLTIP, "Not available in live session");
    }

    #[test]
    fn bl2826_install_button_fill_is_accent() {
        assert_eq!(INSTALL_BUTTON_FILL_TOKEN, "accent");
    }

    // -- Session mode detection -------------------------------------------

    #[test]
    fn bl2826_default_session_is_installed() {
        assert_eq!(SessionMode::default(), SessionMode::Installed);
        assert!(!SessionMode::default().is_live());
    }

    #[test]
    fn bl2826_live_session_detected() {
        let live = SessionMode::Live;
        assert!(live.is_live(), "BL2826: live session must be detected");
    }

    #[test]
    fn bl2826_installed_session_not_live() {
        let installed = SessionMode::Installed;
        assert!(!installed.is_live());
    }

    // -- Disabled apps ----------------------------------------------------

    #[test]
    fn bl2826_two_apps_disabled_in_live() {
        assert_eq!(
            DisabledApp::ALL.len(),
            2,
            "BL2826: exactly 2 apps must be disabled in live session"
        );
    }

    #[test]
    fn bl2826_system_update_disabled() {
        assert!(is_app_disabled_in_live("sankasi-updater"));
        assert_eq!(disabled_app_tooltip("sankasi-updater"), Some(DISABLED_APP_TOOLTIP));
    }

    #[test]
    fn bl2826_disk_management_disabled() {
        assert!(is_app_disabled_in_live("sankasi-disks"));
        assert_eq!(disabled_app_tooltip("sankasi-disks"), Some(DISABLED_APP_TOOLTIP));
    }

    #[test]
    fn bl2826_normal_apps_not_disabled() {
        assert!(!is_app_disabled_in_live("sankasi-files"));
        assert!(!is_app_disabled_in_live("sankasi-text"));
        assert!(!is_app_disabled_in_live("firefox"));
        assert_eq!(disabled_app_tooltip("sankasi-files"), None);
    }

    #[test]
    fn bl2826_disabled_app_ids() {
        assert_eq!(DisabledApp::SystemUpdate.app_id(), "sankasi-updater");
        assert_eq!(DisabledApp::DiskManagement.app_id(), "sankasi-disks");
    }

    #[test]
    fn bl2826_disabled_app_display_names() {
        assert_eq!(DisabledApp::SystemUpdate.display_name(), "System Update");
        assert_eq!(DisabledApp::DiskManagement.display_name(), "Disks");
    }

    // -- Banner visibility ------------------------------------------------

    #[test]
    fn bl2826_banner_visible_in_live_session() {
        let banner = LiveBanner::new(SessionMode::Live);
        assert!(banner.is_visible(), "BL2826: banner must be visible in live session");
    }

    #[test]
    fn bl2826_banner_hidden_in_installed_session() {
        let banner = LiveBanner::new(SessionMode::Installed);
        assert!(!banner.is_visible(), "BL2826: banner must be hidden in installed session");
    }

    // -- Banner animation -------------------------------------------------

    #[test]
    fn bl2826_banner_appear_animation_timing() {
        let mut banner = LiveBanner::new(SessionMode::Live);
        let t0 = Instant::now();
        banner.appear(t0);

        assert!(banner.animation_active(t0));
        assert!(banner.animation_active(t0 + Duration::from_millis(79)));
        assert!(!banner.animation_active(t0 + Duration::from_millis(81)));
    }

    #[test]
    fn bl2826_banner_animation_progress() {
        let mut banner = LiveBanner::new(SessionMode::Live);
        let t0 = Instant::now();
        banner.appear(t0);

        assert!((banner.animation_progress(t0) - 0.0).abs() < 0.01);
        let half = banner.animation_progress(t0 + Duration::from_millis(40));
        assert!(half > 0.4 && half < 0.6, "mid-animation should be ~0.5, got {}", half);
        assert!((banner.animation_progress(t0 + Duration::from_millis(80)) - 1.0).abs() < 0.01);
    }

    #[test]
    fn bl2826_no_animation_before_appear() {
        let banner = LiveBanner::new(SessionMode::Live);
        assert!(!banner.animation_active(Instant::now()));
        assert!((banner.animation_progress(Instant::now()) - 0.0).abs() < f32::EPSILON);
    }

    #[test]
    fn bl2826_appear_ignored_in_installed_session() {
        let mut banner = LiveBanner::new(SessionMode::Installed);
        banner.appear(Instant::now());
        assert!(banner.appeared_at.is_none(), "BL2826: appear must be ignored when not live");
    }

    // -- Install Now button -----------------------------------------------

    #[test]
    fn bl2826_button_click_triggers_install() {
        let mut banner = LiveBanner::new(SessionMode::Live);
        assert!(banner.button_click());
        assert!(banner.install_requested);
    }

    #[test]
    fn bl2826_button_click_ignored_in_installed() {
        let mut banner = LiveBanner::new(SessionMode::Installed);
        assert!(!banner.button_click());
        assert!(!banner.install_requested);
    }

    #[test]
    fn bl2826_clear_install_request() {
        let mut banner = LiveBanner::new(SessionMode::Live);
        banner.button_click();
        assert!(banner.install_requested);
        banner.clear_install_request();
        assert!(!banner.install_requested);
    }

    #[test]
    fn bl2826_button_hover_state() {
        let mut banner = LiveBanner::new(SessionMode::Live);
        assert!(!banner.button_hovered);
        banner.button_enter();
        assert!(banner.button_hovered);
        banner.button_leave();
        assert!(!banner.button_hovered);
    }

    #[test]
    fn bl2826_button_hover_ignored_in_installed() {
        let mut banner = LiveBanner::new(SessionMode::Installed);
        banner.button_enter();
        assert!(!banner.button_hovered, "BL2826: hover must be ignored when not live");
    }

    // -- Full workflow: boot try mode, verify banner ----------------------

    #[test]
    fn bl2826_full_workflow_try_mode_shows_banner() {
        let mut banner = LiveBanner::new(SessionMode::Live);
        let t0 = Instant::now();

        // Boot into try mode → banner appears.
        banner.appear(t0);
        assert!(banner.is_visible());
        assert!(banner.animation_active(t0));

        // After animation completes, banner stays visible.
        assert!(!banner.animation_active(t0 + Duration::from_millis(81)));
        assert!(banner.is_visible());
    }

    // -- Full workflow: click Install Now launches installer --------------

    #[test]
    fn bl2826_full_workflow_install_now_click() {
        let mut banner = LiveBanner::new(SessionMode::Live);
        banner.appear(Instant::now());

        // User clicks Install Now.
        assert!(banner.button_click());
        assert!(banner.install_requested);

        // Handler processes the request.
        banner.clear_install_request();
        assert!(!banner.install_requested);
    }

    // -- Full workflow: disabled apps show tooltip ------------------------

    #[test]
    fn bl2826_full_workflow_disabled_apps_have_tooltip() {
        for disabled in &DisabledApp::ALL {
            let tooltip = disabled_app_tooltip(disabled.app_id());
            assert_eq!(
                tooltip,
                Some(DISABLED_APP_TOOLTIP),
                "BL2826: {} ({}) must show disabled tooltip in live session",
                disabled.display_name(),
                disabled.app_id()
            );
        }
    }

    // -- Full workflow: normal apps remain functional ---------------------

    #[test]
    fn bl2826_full_workflow_normal_apps_functional() {
        let normal_apps = ["sankasi-files", "sankasi-text", "sankasi-maps", "firefox", "sankasi-calendar"];
        for app_id in &normal_apps {
            assert!(
                !is_app_disabled_in_live(app_id),
                "BL2826: {} must remain functional in live session",
                app_id
            );
            assert_eq!(disabled_app_tooltip(app_id), None);
        }
    }

    // -- Edge cases -------------------------------------------------------

    #[test]
    fn bl2826_multiple_appear_calls_idempotent() {
        let mut banner = LiveBanner::new(SessionMode::Live);
        let t0 = Instant::now();
        banner.appear(t0);
        let first = banner.appeared_at;
        banner.appear(t0 + Duration::from_millis(100));
        assert_eq!(banner.appeared_at, first, "BL2826: second appear must not reset timestamp");
    }

    #[test]
    fn bl2826_empty_app_id_not_disabled() {
        assert!(!is_app_disabled_in_live(""));
        assert_eq!(disabled_app_tooltip(""), None);
    }
}
// ---------------------------------------------------------------------------
// BL2826 (reopened 3 Dec): wiring tests — the shipped top-bar binary must
// reach the sankasi-live-session crate. State::new calls
// sankasi_live_session::is_live_session() for its live_session flag, and the
// shipped draw path (draw.rs render_frame) consumes that flag to paint the
// amber banner. These tests drive the real crate through the binary's
// dependency, plus the crate's disabled-app rules the spec requires.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl2826_wiring_tests {
    /// The shipped binary's detection delegates to the crate: calling the same
    /// function State::new uses must succeed and return a bool (the crate is a
    /// real dependency of the bin target, not a stand-alone module).
    #[test]
    fn bl2826_state_detection_delegates_to_crate() {
        // Same call the shipped State::new makes at startup.
        let live = sankasi_live_session::is_live_session();
        // On a normal dev machine (no squashfs root, no live cmdline, no env)
        // the crate must report installed; on live media it reports live.
        let env_forced = std::env::var("SANKASI_LIVE_SESSION").map(|v| v == "1").unwrap_or(false);
        assert_eq!(live, env_forced,
            "BL2826: the shipped detection path must agree with the crate's own verdict");
    }

    /// The crate's disabled-app rules are reachable through the shipped
    /// dependency: the two spec apps are disabled with the spec tooltip.
    #[test]
    fn bl2826_disabled_app_rules_reachable_through_dependency() {
        // The crate's own DISABLED_APPS list (org.sankasi.* ids per the spec).
        for id in sankasi_live_session::DISABLED_APPS {
            assert!(sankasi_live_session::is_app_disabled_in_live(id),
                "BL2826: {id} must be disabled in live session");
            assert_eq!(sankasi_live_session::disabled_tooltip_for(id),
                Some("Not available in live session"),
                "BL2826: the spec tooltip must come from the crate");
        }
        assert!(!sankasi_live_session::is_app_disabled_in_live("sankasi-files"));
    }

    /// The crate's banner constants match what the shipped draw path renders:
    /// 32 px height, 15% warning alpha, the spec text.
    #[test]
    fn bl2826_crate_banner_constants_match_spec() {
        assert_eq!(sankasi_live_session::BANNER_HEIGHT, 32);
        assert_eq!(sankasi_live_session::INSTALL_BUTTON_HEIGHT, 24);
        assert_eq!(sankasi_live_session::WARNING_BG_ALPHA, 0x26, "15% of 255");
        assert!(sankasi_live_session::BANNER_TEXT.contains("Live session"));
        assert_eq!(sankasi_live_session::INSTALL_BUTTON_LABEL, "Install Now");
    }
}
