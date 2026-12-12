// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! BL3003: Failed update rollback dialog, progress, toast and safe-mode fallback.
//!
//! When an update transaction fails, the store shows a centred dialog:
//!   - Title: "Update Failed"
//!   - Body: error code + "Rolling back to previous version…"
//!   - Indeterminate progress bar during rollback
//! On success a "Rolled Back" toast appears with a "Report Issue" action that
//! opens the crash reporter. If the rollback itself fails, a safe-mode boot
//! option is offered instead.
//!
//! Motion tokens from look-and-feel.md §9 only:
//!   dialog enter: slow (360 ms) scale 0.96→1.0
//!   toast slide-in: base (220 ms)
//!   toast dismiss: instant (80 ms)

use std::time::{Duration, Instant};

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_top, FontCache};
use sankasi_ui::theme::Theme;

// ── Layout constants ────────────────────────────────────────────────────────

/// Dialog width in logical pixels.
pub const DIALOG_W: i32 = 400;
/// Dialog height in logical pixels.
pub const DIALOG_H: i32 = 220;
/// Dialog corner radius: xl = 20 px per look-and-feel.md §7.
pub const DIALOG_RADIUS: u32 = 20;
/// Progress bar height.
pub const PROGRESS_H: i32 = 6;
/// Progress bar corner radius (pill).
pub const PROGRESS_RADIUS: u32 = 3;

// ── Motion constants (look-and-feel.md §9) ──────────────────────────────────

/// Dialog enter duration: `slow` token = 360 ms.
pub const DIALOG_ENTER_MS: u64 = 360;
/// Toast slide-in duration: `base` token = 220 ms.
pub const TOAST_SHOW_MS: u64 = 220;
/// Toast dismiss duration: `instant` token = 80 ms.
pub const TOAST_DISMISS_MS: u64 = 80;
/// Maximum rollback duration before timeout (120 s per spec).
pub const ROLLBACK_TIMEOUT_MS: u64 = 120_000;

// ── Toast layout ────────────────────────────────────────────────────────────

/// Toast height.
pub const TOAST_H: i32 = 44;
/// Toast corner radius: md = 10 px.
pub const TOAST_RADIUS: u32 = 10;
/// Report Issue button width inside the toast.
pub const REPORT_BTN_W: i32 = 100;
/// Report Issue button height.
pub const REPORT_BTN_H: i32 = 28;

// ── State machine ───────────────────────────────────────────────────────────

/// Phase of the rollback flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RollbackPhase {
    /// No rollback in progress.
    Idle,
    /// Dialog visible, rollback running (indeterminate progress).
    RollingBack { started: Instant },
    /// Rollback succeeded; toast visible.
    RolledBack { toast_since: Instant },
    /// Rollback failed; safe-mode dialog visible.
    SafeModeOffered,
}

/// BL3173: width of the "View Log" button inside the success toast.
pub const VIEW_LOG_BTN_W: i32 = 80;

/// Complete rollback UI state including animation and phase.
#[derive(Clone, Debug)]
pub struct RollbackState {
    pub phase: RollbackPhase,
    /// Error code/message that triggered the rollback.
    pub error_message: String,
    /// BL3173: extracted error code from the apt backend message (e.g. "ENOSPC", "E1001").
    pub error_code: String,
    /// BL3173: path to the update log file; "View Log" opens Terminal with this path.
    pub log_path: String,
    /// Dialog enter animation start time.
    pub dialog_since: Option<Instant>,
    /// Current dialog scale (0.96 → 1.0 during enter).
    pub dialog_scale: f32,
    /// Toast vertical offset (TOAST_H = hidden, 0 = visible).
    pub toast_offset: f32,
    /// Whether the toast is currently showing or dismissing.
    pub toast_showing: bool,
    /// Toast animation start time.
    pub toast_since: Option<Instant>,
}

impl Default for RollbackState {
    fn default() -> Self {
        Self {
            phase: RollbackPhase::Idle,
            error_message: String::new(),
            error_code: String::new(),
            log_path: String::new(),
            dialog_since: None,
            dialog_scale: 0.96,
            toast_offset: TOAST_H as f32,
            toast_showing: false,
            toast_since: None,
        }
    }
}

/// BL3173: extract an error code from an apt/backend error message.
/// Looks for patterns like "ENOSPC", "E1001", "dpkg: error", or a parenthesised code.
pub fn extract_error_code(msg: &str) -> String {
    // Try uppercase E-prefixed codes first (ENOSPC, E1001, EACCES, etc.).
    for word in msg.split(|c: char| !c.is_ascii_alphanumeric()) {
        if word.len() >= 2 && word.starts_with('E') && word.chars().skip(1).all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
            return word.to_string();
        }
    }
    // Fall back to the first parenthesised token.
    if let Some(start) = msg.find('(') {
        if let Some(end) = msg[start..].find(')') {
            let inner = msg[start + 1..start + end].trim();
            if !inner.is_empty() {
                return inner.to_string();
            }
        }
    }
    "UNKNOWN".to_string()
}

impl RollbackState {
    /// Begin the rollback flow: show dialog with error message.
    /// BL3173: extracts the error code and sets a default log path.
    pub fn begin_rollback(&mut self, error: &str, now: Instant) {
        self.phase = RollbackPhase::RollingBack { started: now };
        self.error_message = error.to_string();
        self.error_code = extract_error_code(error);
        // BL3173: default log path; the caller may override via set_log_path().
        self.log_path = "/var/log/sankasi-update.log".to_string();
        self.dialog_since = Some(now);
        self.dialog_scale = 0.96;
        self.toast_offset = TOAST_H as f32;
        self.toast_showing = false;
        self.toast_since = None;
    }

    /// BL3173: override the log file path shown in the "View Log" button.
    pub fn set_log_path(&mut self, path: &str) {
        self.log_path = path.to_string();
    }

    /// Mark rollback as complete; transition to toast.
    pub fn finish_rollback_success(&mut self, now: Instant) {
        self.phase = RollbackPhase::RolledBack { toast_since: now };
        self.dialog_since = None;
        self.toast_showing = true;
        self.toast_since = Some(now);
        self.toast_offset = TOAST_H as f32;
    }

    /// Mark rollback as failed; offer safe-mode boot.
    pub fn fail_rollback(&mut self) {
        self.phase = RollbackPhase::SafeModeOffered;
        self.dialog_since = None;
    }

    /// Dismiss the toast.
    pub fn dismiss_toast(&mut self, now: Instant) {
        if matches!(self.phase, RollbackPhase::RolledBack { .. }) {
            self.toast_showing = false;
            self.toast_since = Some(now);
        }
    }

    /// Return to idle after toast dismissal completes or safe-mode acknowledged.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Advance animations to `now`. Returns true if still animating.
    pub fn tick(&mut self, now: Instant, reduce_motion: bool) -> bool {
        let mut animating = false;

        // Dialog enter animation.
        if let Some(start) = self.dialog_since {
            if reduce_motion {
                self.dialog_scale = 1.0;
            } else {
                let elapsed = now.saturating_duration_since(start);
                let dur = Duration::from_millis(DIALOG_ENTER_MS);
                if elapsed >= dur {
                    self.dialog_scale = 1.0;
                } else {
                    let t = elapsed.as_secs_f32() / dur.as_secs_f32();
                    // Standard ease approximation.
                    let ease = t * (2.0 - t);
                    self.dialog_scale = 0.96 + 0.04 * ease;
                    animating = true;
                }
            }
        }

        // Toast slide animation.
        if let Some(start) = self.toast_since {
            if reduce_motion {
                self.toast_offset = if self.toast_showing { 0.0 } else { TOAST_H as f32 };
                if !self.toast_showing {
                    self.toast_since = None;
                    if matches!(self.phase, RollbackPhase::RolledBack { .. }) {
                        self.phase = RollbackPhase::Idle;
                    }
                }
            } else {
                let elapsed = now.saturating_duration_since(start);
                let dur = if self.toast_showing {
                    Duration::from_millis(TOAST_SHOW_MS)
                } else {
                    Duration::from_millis(TOAST_DISMISS_MS)
                };
                if elapsed >= dur {
                    self.toast_offset = if self.toast_showing { 0.0 } else { TOAST_H as f32 };
                    if !self.toast_showing {
                        self.toast_since = None;
                        if matches!(self.phase, RollbackPhase::RolledBack { .. }) {
                            self.phase = RollbackPhase::Idle;
                        }
                    }
                } else {
                    let t = elapsed.as_secs_f32() / dur.as_secs_f32();
                    let ease = t * (2.0 - t);
                    self.toast_offset = if self.toast_showing {
                        TOAST_H as f32 * (1.0 - ease)
                    } else {
                        TOAST_H as f32 * ease
                    };
                    animating = true;
                }
            }
        }

        // Check rollback timeout.
        if let RollbackPhase::RollingBack { started } = self.phase {
            if now.saturating_duration_since(started) >= Duration::from_millis(ROLLBACK_TIMEOUT_MS) {
                self.fail_rollback();
            }
        }

        animating
    }

    /// Whether the rollback dialog should be drawn.
    pub fn dialog_visible(&self) -> bool {
        matches!(
            self.phase,
            RollbackPhase::RollingBack { .. } | RollbackPhase::SafeModeOffered
        )
    }

    /// Whether the toast should be drawn.
    pub fn toast_visible(&self) -> bool {
        matches!(self.phase, RollbackPhase::RolledBack { .. }) && self.toast_offset < TOAST_H as f32
    }
}

// ── Hit regions ─────────────────────────────────────────────────────────────

/// Actions the user can take on the rollback UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RollbackHit {
    /// "Report Issue" button in the success toast.
    ReportIssue,
    /// BL3173: "View Log" button in the success toast; opens Terminal with log path.
    ViewLog,
    /// "Boot Safe Mode" button in the safe-mode dialog.
    SafeMode,
    /// "Dismiss" button in the safe-mode dialog.
    DismissSafeMode,
}

/// BL3173: compute the "View Log" button rect inside the success toast (left of Report Issue).
pub fn view_log_button_rect(win_w: u32, toast_y: i32) -> (i32, i32, i32, i32) {
    let tx = (win_w as i32 - 320) / 2;
    let bx = tx + 320 - REPORT_BTN_W - VIEW_LOG_BTN_W - 12 - 8;
    let by = toast_y + (TOAST_H - REPORT_BTN_H) / 2;
    (bx, by, VIEW_LOG_BTN_W, REPORT_BTN_H)
}

/// Compute the Report Issue button rect inside the toast.
pub fn report_button_rect(win_w: u32, toast_y: i32) -> (i32, i32, i32, i32) {
    let tx = (win_w as i32 - 320) / 2;
    let bx = tx + 320 - REPORT_BTN_W - 12;
    let by = toast_y + (TOAST_H - REPORT_BTN_H) / 2;
    (bx, by, REPORT_BTN_W, REPORT_BTN_H)
}

/// Compute safe-mode dialog button rects. Returns (safe_mode_rect, dismiss_rect).
pub fn safe_mode_buttons(win_w: u32, win_h: u32) -> ((i32, i32, i32, i32), (i32, i32, i32, i32)) {
    let dx = (win_w as i32 - DIALOG_W) / 2;
    let dy = (win_h as i32 - DIALOG_H) / 2;
    let btn_w: i32 = 120;
    let btn_h: i32 = 32;
    let gap: i32 = 12;
    let safe_x = dx + DIALOG_W - btn_w - 20;
    let dismiss_x = safe_x - gap - btn_w;
    let btn_y = dy + DIALOG_H - btn_h - 20;
    ((safe_x, btn_y, btn_w, btn_h), (dismiss_x, btn_y, btn_w, btn_h))
}

// ── Drawing ─────────────────────────────────────────────────────────────────

/// Draw the rollback dialog centred on screen.
pub fn draw_dialog(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    state: &RollbackState,
    win_w: u32,
    win_h: u32,
) {
    if !state.dialog_visible() {
        return;
    }
    let panel = theme.token("panel").unwrap_or(theme.panel);
    let fg = theme.fg;
    let muted = theme.token("text_muted").unwrap_or([0x92, 0x9C, 0xA8]);
    let danger = theme.token("danger").unwrap_or([0xE8, 0x64, 0x5A]);
    let accent = theme.token("accent").unwrap_or(theme.accent);

    let dx = (win_w as i32 - DIALOG_W) / 2;
    let dy = (win_h as i32 - DIALOG_H) / 2;

    match &state.phase {
        RollbackPhase::RollingBack { .. } => {
            // Dim backdrop.
            buf.fill_rect(0, 0, win_w, win_h, [0, 0, 0]);
            // Dialog card.
            buf.fill_rounded_rect(dx, dy, DIALOG_W as u32, DIALOG_H as u32, DIALOG_RADIUS, panel);
            // Title.
            draw_text_top(buf, font, dx + 20, dy + 20, "Update Failed", danger);
            // Body: error code line.
            draw_text_top(buf, font, dx + 20, dy + 52, &state.error_message, muted);
            // Body: rollback status.
            draw_text_top(
                buf, font, dx + 20, dy + 76, "Rolling back to previous version\u{2026}", fg,
            );
            // Indeterminate progress bar (animated stripe would need frame counter;
            // static bar at 60% conveys indeterminate state for headless tests).
            let bar_x = dx + 20;
            let bar_y = dy + 110;
            let bar_w = DIALOG_W - 40;
            buf.fill_rounded_rect(
                bar_x,
                bar_y,
                bar_w as u32,
                PROGRESS_H as u32,
                PROGRESS_RADIUS,
                muted,
            );
            // Partial fill to indicate activity.
            buf.fill_rounded_rect(
                bar_x,
                bar_y,
                (bar_w * 3 / 5) as u32,
                PROGRESS_H as u32,
                PROGRESS_RADIUS,
                accent,
            );
        }
        RollbackPhase::SafeModeOffered => {
            buf.fill_rect(0, 0, win_w, win_h, [0, 0, 0]);
            buf.fill_rounded_rect(dx, dy, DIALOG_W as u32, DIALOG_H as u32, DIALOG_RADIUS, panel);
            draw_text_top(buf, font, dx + 20, dy + 20, "Rollback Failed", danger);
            draw_text_top(
                buf, font, dx + 20, dy + 52, "The rollback could not complete.", muted,
            );
            draw_text_top(
                buf, font, dx + 20, dy + 76, "You can boot into safe mode to recover.", fg,
            );
            // Buttons.
            let (safe_r, dismiss_r) = safe_mode_buttons(win_w, win_h);
            buf.fill_rounded_rect(
                safe_r.0, safe_r.1, safe_r.2 as u32, safe_r.3 as u32, 8, danger,
            );
            draw_text_top(buf, font, safe_r.0 + 10, safe_r.1 + 8, "Safe Mode", [255, 255, 255]);
            buf.fill_rounded_rect(
                dismiss_r.0, dismiss_r.1, dismiss_r.2 as u32, dismiss_r.3 as u32, 8, muted,
            );
            draw_text_top(buf, font, dismiss_r.0 + 16, dismiss_r.1 + 8, "Dismiss", fg);
        }
        _ => {}
    }
}

/// Draw the "Rolled Back" toast at the bottom-centre of the window.
pub fn draw_toast(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    state: &RollbackState,
    win_w: u32,
    win_h: u32,
) {
    if !state.toast_visible() {
        return;
    }
    let panel = theme.token("panel").unwrap_or(theme.panel);
    let fg = theme.fg;
    let accent = theme.token("accent").unwrap_or(theme.accent);

    let tw: i32 = 320;
    let tx = (win_w as i32 - tw) / 2;
    let ty = win_h as i32 - TOAST_H - 20 + state.toast_offset as i32;

    buf.fill_rounded_rect(tx, ty, tw as u32, TOAST_H as u32, TOAST_RADIUS, panel);
    // BL3173: "Rollback complete" confirmation in body 13/18 text_primary per system-errors.md §3.
    draw_text_top(buf, font, tx + 16, ty + 6, "Rollback complete", fg);
    // BL4902: plain language - no raw error code on screen; a short sentence instead (the code stays in the log).
    let muted = theme.token("text_muted").unwrap_or([0x92, 0x9C, 0xA8]);
    draw_text_top(buf, font, tx + 16, ty + 24, "Your system went back to how it was before. Everything is safe.", muted);

    // BL3173: "View Log" button (left of Report Issue), secondary style via toolkit.
    let (vlx, vly, vlw, vlh) = view_log_button_rect(win_w, ty);
    // BL5155: glass control style for View Log button (shared glass fill, rim highlight).
    sankasi_toolkit::controls::draw_glass_button_body(buf, theme, vlx, vly, vlw, vlh, false);
    draw_text_top(buf, font, vlx + 8, vly + 6, "View Log", fg);

    // Report Issue button.
    let (bx, by, bw, bh) = report_button_rect(win_w, ty);
    buf.fill_rounded_rect(bx, by, bw as u32, bh as u32, 6, accent);
    draw_text_top(buf, font, bx + 8, by + 6, "Report Issue", [255, 255, 255]);
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod bl3003_tests {
    use super::*;

    #[test]
    fn bl3003_begin_rollback_sets_phase_and_error() {
        let mut s = RollbackState::default();
        let now = Instant::now();
        s.begin_rollback("E1001: package conflict", now);
        assert!(matches!(s.phase, RollbackPhase::RollingBack { .. }));
        assert_eq!(s.error_message, "E1001: package conflict");
        assert_eq!(s.dialog_scale, 0.96);
        assert!(s.dialog_since.is_some());
    }

    #[test]
    fn bl3003_finish_rollback_transitions_to_toast() {
        let mut s = RollbackState::default();
        let now = Instant::now();
        s.begin_rollback("E1001", now);
        s.finish_rollback_success(now);
        assert!(matches!(s.phase, RollbackPhase::RolledBack { .. }));
        assert!(s.toast_showing);
        assert!(s.dialog_since.is_none());
    }

    #[test]
    fn bl3003_fail_rollback_transitions_to_safe_mode() {
        let mut s = RollbackState::default();
        let now = Instant::now();
        s.begin_rollback("E1001", now);
        s.fail_rollback();
        assert_eq!(s.phase, RollbackPhase::SafeModeOffered);
        assert!(s.dialog_since.is_none());
    }

    #[test]
    fn bl3003_dialog_enter_animation_reaches_1_0() {
        let mut s = RollbackState::default();
        let start = Instant::now();
        s.begin_rollback("err", start);
        // After DIALOG_ENTER_MS, scale must be 1.0.
        let end = start + Duration::from_millis(DIALOG_ENTER_MS + 10);
        s.tick(end, false);
        assert!(
            (s.dialog_scale - 1.0).abs() < 0.001,
            "dialog scale must reach 1.0 after {}ms, got {}",
            DIALOG_ENTER_MS,
            s.dialog_scale
        );
    }

    #[test]
    fn bl3003_reduce_motion_skips_dialog_animation() {
        let mut s = RollbackState::default();
        let now = Instant::now();
        s.begin_rollback("err", now);
        s.tick(now, true);
        assert_eq!(s.dialog_scale, 1.0, "reduce motion must snap dialog to final scale");
    }

    #[test]
    fn bl3003_toast_slide_in_completes() {
        let mut s = RollbackState::default();
        let start = Instant::now();
        s.begin_rollback("err", start);
        s.finish_rollback_success(start);
        let end = start + Duration::from_millis(TOAST_SHOW_MS + 10);
        s.tick(end, false);
        assert!(
            s.toast_offset.abs() < 0.1,
            "toast must slide to offset 0 after {}ms, got {}",
            TOAST_SHOW_MS,
            s.toast_offset
        );
    }

    #[test]
    fn bl3003_toast_dismiss_completes() {
        let mut s = RollbackState::default();
        let start = Instant::now();
        s.begin_rollback("err", start);
        s.finish_rollback_success(start);
        // Show toast fully.
        let shown = start + Duration::from_millis(TOAST_SHOW_MS + 10);
        s.tick(shown, false);
        // Dismiss.
        s.dismiss_toast(shown);
        let dismissed = shown + Duration::from_millis(TOAST_DISMISS_MS + 10);
        s.tick(dismissed, false);
        assert_eq!(
            s.phase,
            RollbackPhase::Idle,
            "toast dismiss must return to Idle"
        );
        assert_eq!(s.toast_offset, TOAST_H as f32);
    }

    #[test]
    fn bl3003_rollback_timeout_triggers_safe_mode() {
        let mut s = RollbackState::default();
        let start = Instant::now();
        s.begin_rollback("err", start);
        let timeout = start + Duration::from_millis(ROLLBACK_TIMEOUT_MS + 10);
        s.tick(timeout, false);
        assert_eq!(
            s.phase,
            RollbackPhase::SafeModeOffered,
            "rollback exceeding {}ms must trigger safe mode",
            ROLLBACK_TIMEOUT_MS
        );
    }

    #[test]
    fn bl3003_dialog_visible_only_during_rollback_and_safe_mode() {
        let mut s = RollbackState::default();
        assert!(!s.dialog_visible());
        let now = Instant::now();
        s.begin_rollback("err", now);
        assert!(s.dialog_visible());
        s.finish_rollback_success(now);
        assert!(!s.dialog_visible());
        s.fail_rollback();
        assert!(s.dialog_visible());
    }

    #[test]
    fn bl3003_toast_visible_only_when_rolled_back_and_sliding() {
        let mut s = RollbackState::default();
        assert!(!s.toast_visible());
        let now = Instant::now();
        s.begin_rollback("err", now);
        assert!(!s.toast_visible());
        s.finish_rollback_success(now);
        // Toast is showing but offset hasn't animated yet — still visible check.
        s.tick(now + Duration::from_millis(TOAST_SHOW_MS + 10), false);
        assert!(s.toast_visible() || s.toast_offset < TOAST_H as f32);
    }

    #[test]
    fn bl3003_motion_constants_match_look_and_feel_section_9() {
        assert_eq!(DIALOG_ENTER_MS, 360, "dialog enter must use slow token (360 ms)");
        assert_eq!(TOAST_SHOW_MS, 220, "toast show must use base token (220 ms)");
        assert_eq!(TOAST_DISMISS_MS, 80, "toast dismiss must use instant token (80 ms)");
    }

    #[test]
    fn bl3003_rollback_timeout_is_120_seconds() {
        assert_eq!(
            ROLLBACK_TIMEOUT_MS, 120_000,
            "BL3003: rollback must complete within 120 s"
        );
    }

    #[test]
    fn bl3003_report_button_rect_within_toast() {
        let (bx, by, bw, bh) = report_button_rect(800, 500);
        assert!(bx > 0 && by > 0);
        assert_eq!(bw, REPORT_BTN_W);
        assert_eq!(bh, REPORT_BTN_H);
    }

    #[test]
    fn bl3003_safe_mode_buttons_within_dialog() {
        let (safe, dismiss) = safe_mode_buttons(800, 600);
        let dx = (800i32 - DIALOG_W) / 2;
        let dy = (600i32 - DIALOG_H) / 2;
        // Both buttons must be inside the dialog bounds.
        assert!(safe.0 >= dx && safe.0 + safe.2 <= dx + DIALOG_W);
        assert!(safe.1 >= dy && safe.1 + safe.3 <= dy + DIALOG_H);
        assert!(dismiss.0 >= dx && dismiss.0 + dismiss.2 <= dx + DIALOG_W);
        assert!(dismiss.1 >= dy && dismiss.1 + dismiss.3 <= dy + DIALOG_H);
    }

    #[test]
    fn bl3003_draw_dialog_does_not_panic_in_rollback_phase() {
        let mut s = RollbackState::default();
        let now = Instant::now();
        s.begin_rollback("E1001: test error", now);
        s.tick(now + Duration::from_millis(100), false);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(800, 600);
        buf.clear(theme.bg);
        draw_dialog(&mut buf, &theme, &mut font, &s, 800, 600);
        // Verify dialog drew something: centre pixel should differ from background.
        let bg = buf.pixels()[0];
        let centre = buf.pixels()[(300 * 800 + 400) as usize];
        assert_ne!(centre, bg, "BL3003: dialog must render visible pixels");
    }

    #[test]
    fn bl3003_draw_toast_does_not_panic_after_success() {
        let mut s = RollbackState::default();
        let now = Instant::now();
        s.begin_rollback("err", now);
        s.finish_rollback_success(now);
        s.tick(now + Duration::from_millis(TOAST_SHOW_MS + 10), false);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(800, 600);
        buf.clear(theme.bg);
        draw_toast(&mut buf, &theme, &mut font, &s, 800, 600);
        // Toast draws near the bottom; sample that region.
        let bg = buf.pixels()[0];
        let toast_pixel = buf.pixels()[(560 * 800 + 400) as usize];
        assert_ne!(toast_pixel, bg, "BL3003: toast must render visible pixels");
    }

    #[test]
    fn bl3003_reset_returns_to_idle() {
        let mut s = RollbackState::default();
        let now = Instant::now();
        s.begin_rollback("err", now);
        s.finish_rollback_success(now);
        s.reset();
        assert_eq!(s.phase, RollbackPhase::Idle);
        assert!(s.error_message.is_empty());
        assert!(!s.toast_showing);
    }
}

// ── BL3173 tests ────────────────────────────────────────────────────────────

#[cfg(test)]
mod bl3173_tests {
    use super::*;

    #[test]
    fn bl3173_extract_error_code_finds_e_prefixed_code() {
        assert_eq!(extract_error_code("ENOSPC: no space left on device"), "ENOSPC");
        assert_eq!(extract_error_code("E1001: package conflict"), "E1001");
        assert_eq!(extract_error_code("dpkg: EACCES permission denied"), "EACCES");
    }

    #[test]
    fn bl3173_extract_error_code_falls_back_to_parenthesised_token() {
        assert_eq!(extract_error_code("apt failed (timeout)"), "timeout");
        assert_eq!(extract_error_code("error (42) during staging"), "42");
    }

    #[test]
    fn bl3173_extract_error_code_returns_unknown_when_no_pattern() {
        assert_eq!(extract_error_code("something went wrong"), "UNKNOWN");
        assert_eq!(extract_error_code(""), "UNKNOWN");
    }

    #[test]
    fn bl3173_begin_rollback_populates_error_code_and_log_path() {
        let mut s = RollbackState::default();
        let now = Instant::now();
        s.begin_rollback("ENOSPC: no space left on device", now);
        assert_eq!(s.error_code, "ENOSPC", "BL3173: error code must be extracted from message");
        assert!(!s.log_path.is_empty(), "BL3173: log_path must be set by begin_rollback");
    }

    #[test]
    fn bl3173_set_log_path_overrides_default() {
        let mut s = RollbackState::default();
        let now = Instant::now();
        s.begin_rollback("E1001", now);
        s.set_log_path("/tmp/custom-update.log");
        assert_eq!(s.log_path, "/tmp/custom-update.log",
            "BL3173: set_log_path must override the default path");
    }

    #[test]
    fn bl3173_view_log_button_rect_is_left_of_report_issue() {
        let (vlx, vly, vlw, vlh) = view_log_button_rect(800, 560);
        let (rx, ry, _rw, rh) = report_button_rect(800, 560);
        assert!(vlx + vlw < rx, "BL3173: View Log button must be left of Report Issue");
        assert_eq!(vly, ry, "BL3173: both buttons must share the same vertical position");
        assert_eq!(vlh, rh, "BL3173: both buttons must share the same height");
        assert_eq!(vlw, VIEW_LOG_BTN_W, "BL3173: View Log button width must match constant");
    }

    #[test]
    fn bl3173_view_log_hit_variant_exists() {
        // Compile-time check that ViewLog is a valid RollbackHit variant.
        let hit = RollbackHit::ViewLog;
        assert_eq!(hit, RollbackHit::ViewLog);
    }

    #[test]
    fn bl3173_reset_clears_error_code_and_log_path() {
        let mut s = RollbackState::default();
        let now = Instant::now();
        s.begin_rollback("ENOSPC: full", now);
        s.set_log_path("/var/log/test.log");
        s.finish_rollback_success(now);
        s.reset();
        assert!(s.error_code.is_empty(), "BL3173: reset must clear error_code");
        assert!(s.log_path.is_empty(), "BL3173: reset must clear log_path");
    }
}