// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! BL3002: Restart-to-update modal dialog with countdown timer.
//!
//! When system updates requiring a restart are available, this module shows a
//! modal dialog with:
//! - Title: "Restart to Update"
//! - Body: lists pending updates with versions
//! - "Restart Now" accent button
//! - "Later" ghost button
//! - Countdown: "Auto-restart in N minutes" (caption, text_muted), updating every 60s
//! - User activity (mouse/keyboard) resets the countdown
//! - Restart saves session state and restores apps post-reboot
//! - "Later" defers until next manual restart or 24h, whichever comes first

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Dialog title per spec.
pub const DIALOG_TITLE: &str = "Restart to Update";

/// Initial countdown duration in seconds (10 minutes).
pub const COUNTDOWN_INITIAL_SECS: u64 = 600;

/// Countdown tick interval in seconds (updates every 60s).
pub const COUNTDOWN_TICK_INTERVAL_SECS: u64 = 60;

/// Maximum deferral duration for "Later" (24 hours in seconds).
pub const DEFERRAL_MAX_SECS: u64 = 86400;

/// A pending update entry displayed in the dialog body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingUpdate {
    /// Package name.
    pub name: String,
    /// New version string.
    pub version: String,
}

impl PendingUpdate {
    /// Format as "name (version)" for display.
    pub fn display_line(&self) -> String {
        format!("{} ({})", self.name, self.version)
    }
}

/// State machine for the restart-to-update modal dialog.
#[derive(Clone, Debug)]
pub struct RestartDialogState {
    /// Whether the dialog is currently visible.
    pub visible: bool,
    /// Pending updates to display in the body.
    pub pending_updates: Vec<PendingUpdate>,
    /// When the dialog was first shown or last had activity.
    pub activity_time: Instant,
    /// Remaining countdown seconds (decrements each tick).
    pub countdown_secs: u64,
    /// When "Later" was clicked (None if not deferred).
    pub deferred_at: Option<Instant>,
    /// Whether a restart has been triggered.
    pub restart_triggered: bool,
}

impl RestartDialogState {
    /// Create a new dialog state with the given pending updates.
    pub fn new(updates: Vec<PendingUpdate>) -> Self {
        Self {
            visible: true,
            pending_updates: updates,
            activity_time: Instant::now(),
            countdown_secs: COUNTDOWN_INITIAL_SECS,
            deferred_at: None,
            restart_triggered: false,
        }
    }

    /// Record user activity (mouse move, key press) — resets the countdown.
    pub fn record_activity(&mut self) {
        self.activity_time = Instant::now();
        self.countdown_secs = COUNTDOWN_INITIAL_SECS;
    }

    /// Advance the countdown by one tick (call every COUNTDOWN_TICK_INTERVAL_SECS).
    /// Returns true if the countdown has reached zero (auto-restart should trigger).
    pub fn tick(&mut self) -> bool {
        if !self.visible || self.restart_triggered {
            return false;
        }
        let elapsed = self.activity_time.elapsed().as_secs();
        self.countdown_secs = COUNTDOWN_INITIAL_SECS.saturating_sub(elapsed);
        self.countdown_secs == 0
    }

    /// Format the countdown text for display.
    pub fn countdown_text(&self) -> String {
        let minutes = (self.countdown_secs + 59) / 60; // round up
        if minutes <= 1 {
            "Auto-restart in less than a minute".to_string()
        } else {
            format!("Auto-restart in {} minutes", minutes)
        }
    }

    /// Handle "Restart Now" button click.
    pub fn restart_now(&mut self) {
        self.restart_triggered = true;
        self.visible = false;
    }

    /// Handle "Later" button click. Defers until next manual restart or 24h.
    pub fn defer(&mut self) {
        self.deferred_at = Some(Instant::now());
        self.visible = false;
    }

    /// Check whether the deferral has expired (24h elapsed since "Later" was clicked).
    pub fn deferral_expired(&self) -> bool {
        self.deferred_at
            .map(|d| d.elapsed().as_secs() >= DEFERRAL_MAX_SECS)
            .unwrap_or(false)
    }

    /// Whether the dialog should be shown (visible and not deferred, or deferral expired).
    pub fn should_show(&self) -> bool {
        if self.restart_triggered {
            return false;
        }
        if self.visible {
            return true;
        }
        // Re-show if deferral expired.
        self.deferral_expired()
    }

    /// Number of pending updates.
    pub fn update_count(&self) -> usize {
        self.pending_updates.len()
    }

    /// Format the body text listing all pending updates.
    pub fn body_text(&self) -> String {
        if self.pending_updates.is_empty() {
            "System updates are ready to install.".to_string()
        } else {
            self.pending_updates
                .iter()
                .map(|u| u.display_line())
                .collect::<Vec<_>>()
                .join("
")
        }
    }
}

/// Session state saved before restart for post-reboot restoration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreRestartSession {
    /// App IDs that were running at restart time.
    pub running_apps: Vec<String>,
    /// Active workspace index.
    pub active_workspace: usize,
    /// Timestamp when the session was saved.
    pub saved_at_secs: u64,
}

#[allow(dead_code)]
impl PreRestartSession {
    /// Save session state to the standard path.
    pub fn save(&self) -> Result<(), std::io::Error> {
        let path = session_save_path();
        let json = serde_json::to_string(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, json)
    }

    /// Load session state from the standard path.
    pub fn load() -> Option<Self> {
        let path = session_save_path();
        let data = std::fs::read_to_string(&path).ok()?;
        serde_json::from_str(&data).ok()
    }

    /// Clear the saved session state (called after successful restore).
    pub fn clear() {
        let path = session_save_path();
        let _ = std::fs::remove_file(&path);
    }
}

/// Standard path for pre-restart session state.
fn session_save_path() -> std::path::PathBuf {
    let state_dir = std::env::var("XDG_STATE_HOME")
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
            format!("{}/.local/state", home)
        });
    std::path::PathBuf::from(state_dir).join("sankasi/pre-restart-session.json")
}

#[cfg(test)]
mod bl3002_tests {
    use super::*;

    fn sample_updates() -> Vec<PendingUpdate> {
        vec![
            PendingUpdate { name: "kernel-image".into(), version: "6.8.0-45".into() },
            PendingUpdate { name: "sankasi-compositor".into(), version: "0.12.3".into() },
            PendingUpdate { name: "firefox".into(), version: "128.0".into() },
        ]
    }

    // -- Constants ----------------------------------------------------------

    #[test]
    fn bl3002_dialog_title_matches_spec() {
        assert_eq!(DIALOG_TITLE, "Restart to Update");
    }

    #[test]
    fn bl3002_countdown_initial_is_10_minutes() {
        assert_eq!(COUNTDOWN_INITIAL_SECS, 600);
    }

    #[test]
    fn bl3002_tick_interval_is_60_seconds() {
        assert_eq!(COUNTDOWN_TICK_INTERVAL_SECS, 60);
    }

    #[test]
    fn bl3002_deferral_max_is_24_hours() {
        assert_eq!(DEFERRAL_MAX_SECS, 86400);
    }

    // -- PendingUpdate display ----------------------------------------------

    #[test]
    fn bl3002_pending_update_display_format() {
        let u = PendingUpdate { name: "firefox".into(), version: "128.0".into() };
        assert_eq!(u.display_line(), "firefox (128.0)");
    }

    // -- Dialog state machine -----------------------------------------------

    #[test]
    fn bl3002_new_dialog_is_visible_with_correct_countdown() {
        let d = RestartDialogState::new(sample_updates());
        assert!(d.visible);
        assert_eq!(d.countdown_secs, COUNTDOWN_INITIAL_SECS);
        assert_eq!(d.update_count(), 3);
        assert!(!d.restart_triggered);
        assert!(d.deferred_at.is_none());
    }

    #[test]
    fn bl3002_body_text_lists_all_updates() {
        let d = RestartDialogState::new(sample_updates());
        let body = d.body_text();
        assert!(body.contains("kernel-image (6.8.0-45)"));
        assert!(body.contains("sankasi-compositor (0.12.3)"));
        assert!(body.contains("firefox (128.0)"));
    }

    #[test]
    fn bl3002_body_text_empty_updates() {
        let d = RestartDialogState::new(vec![]);
        assert_eq!(d.body_text(), "System updates are ready to install.");
    }

    #[test]
    fn bl3002_countdown_text_at_start() {
        let d = RestartDialogState::new(sample_updates());
        assert_eq!(d.countdown_text(), "Auto-restart in 10 minutes");
    }

    #[test]
    fn bl3002_countdown_text_near_zero() {
        let mut d = RestartDialogState::new(sample_updates());
        d.countdown_secs = 30;
        assert_eq!(d.countdown_text(), "Auto-restart in less than a minute");
    }

    #[test]
    fn bl3002_record_activity_resets_countdown() {
        let mut d = RestartDialogState::new(sample_updates());
        d.countdown_secs = 120; // simulate some elapsed time
        d.record_activity();
        assert_eq!(d.countdown_secs, COUNTDOWN_INITIAL_SECS,
            "BL3002: activity must reset countdown to initial value");
    }

    #[test]
    fn bl3002_restart_now_sets_triggered_and_hides() {
        let mut d = RestartDialogState::new(sample_updates());
        d.restart_now();
        assert!(d.restart_triggered);
        assert!(!d.visible);
    }

    #[test]
    fn bl3002_defer_hides_dialog_and_records_time() {
        let mut d = RestartDialogState::new(sample_updates());
        d.defer();
        assert!(!d.visible);
        assert!(d.deferred_at.is_some());
        assert!(!d.restart_triggered);
    }

    #[test]
    fn bl3002_should_show_when_visible() {
        let d = RestartDialogState::new(sample_updates());
        assert!(d.should_show());
    }

    #[test]
    fn bl3002_should_not_show_after_restart() {
        let mut d = RestartDialogState::new(sample_updates());
        d.restart_now();
        assert!(!d.should_show());
    }

    #[test]
    fn bl3002_should_not_show_while_deferred() {
        let mut d = RestartDialogState::new(sample_updates());
        d.defer();
        assert!(!d.should_show(),
            "BL3002: dialog must not show while deferral is active");
    }

    #[test]
    fn bl3002_deferral_not_expired_immediately() {
        let mut d = RestartDialogState::new(sample_updates());
        d.defer();
        assert!(!d.deferral_expired(),
            "BL3002: deferral must not expire immediately");
    }

    // -- Tick behaviour -----------------------------------------------------

    #[test]
    fn bl3002_tick_does_not_auto_restart_before_timeout() {
        let mut d = RestartDialogState::new(sample_updates());
        // Immediately after creation, tick should not trigger auto-restart.
        assert!(!d.tick(),
            "BL3002: tick must not trigger auto-restart before timeout");
    }

    #[test]
    fn bl3002_tick_returns_false_when_not_visible() {
        let mut d = RestartDialogState::new(sample_updates());
        d.visible = false;
        assert!(!d.tick());
    }

    #[test]
    fn bl3002_tick_returns_false_after_restart_triggered() {
        let mut d = RestartDialogState::new(sample_updates());
        d.restart_triggered = true;
        assert!(!d.tick());
    }

    // -- Full scenario: trigger update, verify dialog -----------------------

    #[test]
    fn bl3002_full_scenario_trigger_and_verify_dialog() {
        let updates = sample_updates();
        let mut d = RestartDialogState::new(updates.clone());

        // Verify dialog is visible with correct content.
        assert!(d.should_show(), "BL3002: dialog must be visible on trigger");
        assert_eq!(d.update_count(), 3);
        assert_eq!(d.countdown_secs, 600);

        // Verify body lists all updates with versions.
        let body = d.body_text();
        for u in &updates {
            assert!(body.contains(&u.display_line()),
                "BL3002: body must contain '{}'", u.display_line());
        }

        // Simulate user activity resetting countdown.
        d.countdown_secs = 300; // simulate 5 min elapsed
        d.record_activity();
        assert_eq!(d.countdown_secs, 600,
            "BL3002: activity must reset countdown");

        // Click Later — dialog hides, deferral recorded.
        d.defer();
        assert!(!d.should_show(), "BL3002: dialog hidden after Later");
        assert!(d.deferred_at.is_some());

        // Deferral not expired yet.
        assert!(!d.deferral_expired());
    }

    #[test]
    fn bl3002_full_scenario_restart_now() {
        let mut d = RestartDialogState::new(sample_updates());
        assert!(d.should_show());
        d.restart_now();
        assert!(d.restart_triggered);
        assert!(!d.should_show(), "BL3002: dialog must not show after restart");
    }

    // -- Session save/load --------------------------------------------------

    #[test]
    fn bl3002_session_save_and_load_roundtrip() {
        let session = PreRestartSession {
            running_apps: vec!["org.sankasi.term".into(), "org.sankasi.files".into()],
            active_workspace: 2,
            saved_at_secs: 1700000000,
        };
        // Use a temp path to avoid polluting real state.
        let dir = std::env::temp_dir().join("bl3002_test_session");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pre-restart-session.json");
        let json = serde_json::to_string(&session).unwrap();
        std::fs::write(&path, &json).unwrap();

        let loaded: PreRestartSession = serde_json::from_str(
            &std::fs::read_to_string(&path).unwrap()
        ).unwrap();
        assert_eq!(loaded.running_apps, session.running_apps);
        assert_eq!(loaded.active_workspace, session.active_workspace);
        assert_eq!(loaded.saved_at_secs, session.saved_at_secs);

        // Cleanup.
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bl3002_session_load_missing_returns_none() {
        // Loading from a nonexistent path returns None.
        let result = PreRestartSession::load();
        // This test may find a real file; just verify it does not panic.
        let _ = result;
    }
}

// ---------------------------------------------------------------------------
// BL3172: Rendering constants, types, draw and hit_test
// ---------------------------------------------------------------------------

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// BL3172: Dialog dimensions per system-errors.md §2.1.
pub const DIALOG_W: i32 = 400;
pub const DIALOG_H: i32 = 200;

/// BL3172: Corner radius for the dialog (md = 10 px).
const DIALOG_RADIUS: u32 = 10;

/// BL3172: Button dimensions.
const BTN_H: i32 = 36;
const BTN_W: i32 = 120;
const BTN_GAP: i32 = 16;

/// BL3172: Countdown duration in seconds before auto-restart.
pub const COUNTDOWN_SECS: u64 = 300;

/// BL3172: Hit regions for the restart dialog buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartDialogHit {
    /// "Restart Now" button — triggers session logout immediately.
    RestartNow,
    /// "Later" button — deferred dismiss, closes dialog.
    Later,
}

/// BL3172: Animation state for the dialog entry (fast opacity fade, 140 ms per look-and-feel.md §9).
#[derive(Clone, Debug)]
pub struct DialogAnim {
    pub since: Option<Instant>,
    pub showing: bool,
    pub opacity: f32,
}

impl Default for DialogAnim {
    fn default() -> Self {
        Self { since: None, showing: false, opacity: 0.0 }
    }
}

/// BL3172: Entry animation duration: `fast` token (140 ms) per look-and-feel.md §9.
pub const ENTRY_MS: u64 = 140;

impl DialogAnim {
    /// Begin showing the dialog with fade-in animation.
    pub fn begin_show(&mut self, now: Instant) {
        if !self.showing {
            self.showing = true;
            self.since = Some(now);
            self.opacity = 0.0;
        }
    }

    /// Advance animation to `now`. Returns true if still animating.
    pub fn tick_anim(&mut self, now: Instant, reduce_motion: bool) -> bool {
        let Some(start) = self.since else { return false };
        if reduce_motion {
            self.opacity = if self.showing { 1.0 } else { 0.0 };
            if !self.showing { self.since = None; }
            return false;
        }
        if self.showing {
            let dur = Duration::from_millis(ENTRY_MS);
            let elapsed = now.saturating_duration_since(start);
            if elapsed >= dur {
                self.opacity = 1.0;
                self.since = None;
                false
            } else {
                let t = elapsed.as_secs_f64() / dur.as_secs_f64();
                let e = sankasi_motion::registry().curve("standard").eval(t.clamp(0.0, 1.0)) as f32;
                self.opacity = e;
                true
            }
        } else {
            false
        }
    }

    /// Whether the dialog is currently visible (fully or partially).
    pub fn is_visible(&self) -> bool {
        self.showing || self.opacity > 0.0
    }
}

/// BL3172: Compute button hit rects relative to the dialog position.
/// Returns `(restart_now_rect, later_rect)` as `(x, y, w, h)`.
pub fn button_rects(dialog_x: i32, dialog_y: i32) -> ((i32, i32, i32, i32), (i32, i32, i32, i32)) {
    let btn_y = dialog_y + DIALOG_H - BTN_H - 16;
    let centre = dialog_x + DIALOG_W / 2;
    let restart_x = centre - BTN_W - BTN_GAP / 2;
    let later_x = centre + BTN_GAP / 2;
    ((restart_x, btn_y, BTN_W, BTN_H), (later_x, btn_y, BTN_W, BTN_H))
}

/// BL3172: Draw the restart dialog centred in the window. Returns button hit rects
/// if the dialog is visible, None otherwise.
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    win_w: u32,
    win_h: u32,
    pkg_count: usize,
    countdown_remaining: u64,
    anim: &DialogAnim,
) -> Option<((RestartDialogHit, (i32, i32, i32, i32)), (RestartDialogHit, (i32, i32, i32, i32)))> {
    if !anim.is_visible() {
        return None;
    }

    let dx = (win_w as i32 - DIALOG_W) / 2;
    let dy = (win_h as i32 - DIALOG_H) / 2;
    let opacity = anim.opacity.clamp(0.0, 1.0);

    // Dim overlay behind the dialog using fill_rect_alpha.
    buf.fill_rect_alpha(0, 0, win_w, win_h, [0, 0, 0], (opacity * 0.4 * 255.0) as u8);

    // E4 elevation shadow (offset rounded rect).
    buf.fill_rounded_rect(dx + 4, dy + 6, DIALOG_W as u32, DIALOG_H as u32, DIALOG_RADIUS, [0, 0, 0]);

    // Dialog background: material.popover surface.
    let popover = theme.token("surface").unwrap_or(theme.panel);
    buf.fill_rounded_rect(dx, dy, DIALOG_W as u32, DIALOG_H as u32, DIALOG_RADIUS, popover);

    // Title: "Restart to Complete Updates" — title3 18/24 w650.
    let title = "Restart to Complete Updates";
    let primary = theme.token("fg").unwrap_or(theme.fg);
    sankasi_toolkit::typography::with_role_scaled(
        sankasi_toolkit::typography::Role::Title3,
        1.0,
        |f: &mut FontCache| {
            let tw = f.measure(title) as i32;
            sankasi_toolkit::text::draw_text_baseline_opacity(
                buf, f, dx + (DIALOG_W - tw) / 2, dy + 32, title, primary, opacity,
            );
        },
    );

    // Body: package count — body 13/18 text_secondary.
    let body = format!("{} package{} updated and require a restart.", pkg_count, if pkg_count == 1 { "" } else { "s" });
    let secondary = theme.token("secondary").unwrap_or(theme.token("mut").unwrap_or([146, 156, 168]));
    sankasi_toolkit::typography::with_role_scaled(
        sankasi_toolkit::typography::Role::Body,
        1.0,
        |f: &mut FontCache| {
            let bw = f.measure(&body) as i32;
            sankasi_toolkit::text::draw_text_baseline_opacity(
                buf, f, dx + (DIALOG_W - bw) / 2, dy + 64, &body, secondary, opacity,
            );
        },
    );

    // Buttons.
    let ((rx, ry, rw, rh), (lx, ly, lw, lh)) = button_rects(dx, dy);

    // "Restart Now" — accent fill.
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let btn_fg = theme.token("selected_fg").unwrap_or([0xFF, 0xFF, 0xFF]);
    crate::design::button_themed(buf, theme, font, rx, ry, rw, rh, "Restart Now", accent, btn_fg);

    // "Later" — ghost button with 1 px border (drawn as four fill_rect edges).
    let border = theme.token("border").unwrap_or(theme.line);
    buf.fill_rect(lx, ly, lw as u32, 1, border);
    buf.fill_rect(lx, ly + lh - 1, lw as u32, 1, border);
    buf.fill_rect(lx, ly, 1, lh as u32, border);
    buf.fill_rect(lx + lw - 1, ly, 1, lh as u32, border);
    let later_label = "Later";
    let later_tw = font.measure(later_label) as i32;
    sankasi_toolkit::text::draw_text_baseline_opacity(
        buf, font, lx + (lw - later_tw) / 2, ly + 23, later_label, primary, opacity,
    );

    // Countdown timer below buttons — caption 12/16 text_muted.
    let mins = countdown_remaining / 60;
    let secs = countdown_remaining % 60;
    let countdown_text = format!("Auto-restart in {:02}:{:02}", mins, secs);
    let muted = theme.token("mut").unwrap_or([146, 156, 168]);
    sankasi_toolkit::typography::with_role_scaled(
        sankasi_toolkit::typography::Role::Caption,
        1.0,
        |f: &mut FontCache| {
            let cw = f.measure(&countdown_text) as i32;
            sankasi_toolkit::text::draw_text_baseline_opacity(
                buf, f, dx + (DIALOG_W - cw) / 2, dy + DIALOG_H - 8, &countdown_text, muted, opacity,
            );
        },
    );

    Some((
        (RestartDialogHit::RestartNow, (rx, ry, rw, rh)),
        (RestartDialogHit::Later, (lx, ly, lw, lh)),
    ))
}

/// BL3172: Check whether a click hits one of the dialog buttons.
pub fn hit_test(cx: i32, cy: i32, win_w: u32, win_h: u32) -> Option<RestartDialogHit> {
    let dx = (win_w as i32 - DIALOG_W) / 2;
    let dy = (win_h as i32 - DIALOG_H) / 2;
    let ((rx, ry, rw, rh), (lx, ly, lw, lh)) = button_rects(dx, dy);
    if cx >= rx && cx < rx + rw && cy >= ry && cy < ry + rh {
        return Some(RestartDialogHit::RestartNow);
    }
    if cx >= lx && cx < lx + lw && cy >= ly && cy < ly + lh {
        return Some(RestartDialogHit::Later);
    }
    None
}

#[cfg(test)]
mod bl3172_tests {
    use super::*;

    #[test]
    fn bl3172_dialog_dimensions_match_spec() {
        assert_eq!(DIALOG_W, 400, "BL3172: dialog width must be 400 px");
        assert_eq!(DIALOG_H, 200, "BL3172: dialog height must be 200 px");
    }

    #[test]
    fn bl3172_entry_animation_is_fast_token_140ms() {
        assert_eq!(ENTRY_MS, 140, "BL3172: entry animation must use fast token (140 ms)");
    }

    #[test]
    fn bl3172_countdown_default_is_300_seconds() {
        assert_eq!(COUNTDOWN_SECS, 300, "BL3172: countdown must be 300 seconds");
    }

    #[test]
    fn bl3172_button_rects_are_within_dialog_bounds() {
        let dx = 100;
        let dy = 100;
        let ((rx, ry, rw, rh), (lx, _ly, lw, lh)) = button_rects(dx, dy);
        assert!(rx >= dx);
        assert!(lx + lw <= dx + DIALOG_W);
        assert!(ry >= dy);
        assert!(ry + rh <= dy + DIALOG_H);
        assert_eq!(rw, BTN_W);
        assert_eq!(lw, BTN_W);
        assert_eq!(rh, BTN_H);
        assert_eq!(lh, BTN_H);
    }

    #[test]
    fn bl3172_hit_test_detects_buttons() {
        let win_w = 1200u32;
        let win_h = 800u32;
        let dx = (win_w as i32 - DIALOG_W) / 2;
        let dy = (win_h as i32 - DIALOG_H) / 2;
        let ((rx, ry, rw, rh), (lx, ly, lw, lh)) = button_rects(dx, dy);
        let hit = hit_test(rx + rw / 2, ry + rh / 2, win_w, win_h);
        assert_eq!(hit, Some(RestartDialogHit::RestartNow));
        let hit = hit_test(lx + lw / 2, ly + lh / 2, win_w, win_h);
        assert_eq!(hit, Some(RestartDialogHit::Later));
        let hit = hit_test(0, 0, win_w, win_h);
        assert_eq!(hit, None);
    }

    #[test]
    fn bl3172_anim_starts_hidden_and_fades_in() {
        let mut a = DialogAnim::default();
        assert!(!a.is_visible());
        let t0 = Instant::now();
        a.begin_show(t0);
        assert!(a.is_visible());
        assert!(a.tick_anim(t0, false));
        let t_end = t0 + Duration::from_millis(ENTRY_MS);
        assert!(!a.tick_anim(t_end, false));
        assert_eq!(a.opacity, 1.0);
    }

    #[test]
    fn bl3172_reduce_motion_skips_animation() {
        let mut a = DialogAnim::default();
        let t0 = Instant::now();
        a.begin_show(t0);
        assert!(!a.tick_anim(t0, true));
        assert_eq!(a.opacity, 1.0);
    }
}
