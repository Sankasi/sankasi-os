//! BL2862: Media player fullscreen protocol.
//!
//! F11 or double-click enters fullscreen with 220 ms crossfade (look-and-feel §9);
//! cursor hidden after 1.5 s idle, revealed on motion; Escape exits with matching
//! crossfade; fullscreen preserves playback position and subtitle state;
//! multi-monitor: fullscreen targets the display containing the majority of the
//! window area at toggle time.

/// Fullscreen crossfade duration in milliseconds (look-and-feel §9 standard curve).
pub const CROSSFADE_DURATION_MS: u64 = 220;

/// Cursor auto-hide delay in milliseconds after last motion.
pub const CURSOR_HIDE_DELAY_MS: u64 = 1500;

/// Activation key for fullscreen toggle.
pub const FULLSCREEN_KEY: &str = "F11";

/// Exit key for fullscreen.
pub const EXIT_KEY: &str = "Escape";

/// Window position tolerance in pixels when restoring from fullscreen.
pub const RESTORE_POSITION_TOLERANCE_PX: i32 = 2;

/// A rectangle representing window or monitor geometry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    /// Create a new rectangle.
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self { x, y, width, height }
    }

    /// Compute the area of this rectangle.
    pub fn area(&self) -> u64 {
        self.width as u64 * self.height as u64
    }

    /// Compute the intersection area between two rectangles.
    pub fn intersection_area(&self, other: &Rect) -> u64 {
        let x1 = self.x.max(other.x);
        let y1 = self.y.max(other.y);
        let x2 = (self.x + self.width as i32).min(other.x + other.width as i32);
        let y2 = (self.y + self.height as i32).min(other.y + other.height as i32);
        if x2 > x1 && y2 > y1 {
            (x2 - x1) as u64 * (y2 - y1) as u64
        } else {
            0
        }
    }
}

/// Cursor visibility state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorState {
    Visible,
    Hidden,
}

/// Fullscreen mode state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FullscreenMode {
    Windowed,
    Fullscreen,
}

/// Playback state preserved across fullscreen transitions.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackState {
    /// Current playback position in milliseconds.
    pub position_ms: u64,
    /// Whether subtitles are enabled.
    pub subtitles_enabled: bool,
}

impl PlaybackState {
    /// Create a new playback state.
    pub fn new(position_ms: u64, subtitles_enabled: bool) -> Self {
        Self { position_ms, subtitles_enabled }
    }
}

/// Fullscreen controller managing state transitions, cursor auto-hide,
/// and multi-monitor targeting.
#[derive(Clone, Debug)]
pub struct FullscreenController {
    /// Current fullscreen mode.
    pub mode: FullscreenMode,
    /// Cursor visibility state.
    pub cursor: CursorState,
    /// Saved windowed rect for restore on exit.
    pub saved_rect: Option<Rect>,
    /// Target monitor rect for fullscreen.
    pub target_monitor: Option<Rect>,
    /// Playback state preserved across transitions.
    pub playback: PlaybackState,
    /// Time in ms since last cursor motion (for auto-hide).
    pub cursor_idle_ms: u64,
}

impl FullscreenController {
    /// Create a new controller in windowed mode.
    pub fn new(playback: PlaybackState) -> Self {
        Self {
            mode: FullscreenMode::Windowed,
            cursor: CursorState::Visible,
            saved_rect: None,
            target_monitor: None,
            playback,
            cursor_idle_ms: 0,
        }
    }

    /// Enter fullscreen, saving the current window rect and targeting the
    /// monitor with the majority of window area overlap.
    pub fn enter_fullscreen(&mut self, window_rect: Rect, monitors: &[Rect]) {
        self.saved_rect = Some(window_rect);
        self.target_monitor = select_target_monitor(&window_rect, monitors);
        self.mode = FullscreenMode::Fullscreen;
        self.cursor = CursorState::Visible;
        self.cursor_idle_ms = 0;
    }

    /// Exit fullscreen, restoring the saved window rect.
    /// Returns the restored rect, or None if not in fullscreen.
    pub fn exit_fullscreen(&mut self) -> Option<Rect> {
        if self.mode != FullscreenMode::Fullscreen {
            return None;
        }
        self.mode = FullscreenMode::Windowed;
        self.cursor = CursorState::Visible;
        self.cursor_idle_ms = 0;
        self.saved_rect
    }

    /// Record cursor motion, revealing cursor and resetting idle timer.
    pub fn on_cursor_motion(&mut self) {
        self.cursor = CursorState::Visible;
        self.cursor_idle_ms = 0;
    }

    /// Advance the idle timer by `delta_ms`. Hides cursor if threshold exceeded.
    pub fn tick_cursor_idle(&mut self, delta_ms: u64) {
        if self.mode == FullscreenMode::Fullscreen {
            self.cursor_idle_ms += delta_ms;
            if self.cursor_idle_ms >= CURSOR_HIDE_DELAY_MS {
                self.cursor = CursorState::Hidden;
            }
        }
    }

    /// Whether the controller is currently in fullscreen mode.
    pub fn is_fullscreen(&self) -> bool {
        self.mode == FullscreenMode::Fullscreen
    }

    /// Whether the cursor should be visible.
    pub fn is_cursor_visible(&self) -> bool {
        self.cursor == CursorState::Visible
    }
}

/// Select the monitor that contains the majority of the window area.
/// Returns None if no monitors provided or no overlap.
pub fn select_target_monitor(window: &Rect, monitors: &[Rect]) -> Option<Rect> {
    let mut best: Option<(u64, Rect)> = None;
    for m in monitors {
        let overlap = window.intersection_area(m);
        if overlap > 0 {
            match &best {
                None => best = Some((overlap, *m)),
                Some((best_overlap, _)) if overlap > *best_overlap => {
                    best = Some((overlap, *m));
                }
                _ => {}
            }
        }
    }
    // If no overlap found, fall back to the first monitor
    if best.is_none() && !monitors.is_empty() {
        return Some(monitors[0]);
    }
    best.map(|(_, r)| r)
}

/// Check whether a restored window position is within tolerance of the original.
pub fn is_restore_within_tolerance(original: &Rect, restored: &Rect) -> bool {
    (original.x - restored.x).abs() <= RESTORE_POSITION_TOLERANCE_PX
        && (original.y - restored.y).abs() <= RESTORE_POSITION_TOLERANCE_PX
        && original.width == restored.width
        && original.height == restored.height
}

// ---------------------------------------------------------------------------
// BL2862: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2862_tests {
    use super::*;

    fn sample_playback() -> PlaybackState {
        PlaybackState::new(120_000, true)
    }

    #[test]
    fn bl2862_crossfade_duration_is_220ms() {
        assert_eq!(
            CROSSFADE_DURATION_MS, 220,
            "BL2862: crossfade must be 220 ms per look-and-feel §9"
        );
    }

    #[test]
    fn bl2862_cursor_hide_delay_is_1500ms() {
        assert_eq!(CURSOR_HIDE_DELAY_MS, 1500);
    }

    #[test]
    fn bl2862_activation_key_is_f11() {
        assert_eq!(FULLSCREEN_KEY, "F11");
    }

    #[test]
    fn bl2862_exit_key_is_escape() {
        assert_eq!(EXIT_KEY, "Escape");
    }

    #[test]
    fn bl2862_restore_tolerance_is_2px() {
        assert_eq!(RESTORE_POSITION_TOLERANCE_PX, 2);
    }

    #[test]
    fn bl2862_enter_fullscreen_saves_rect() {
        let mut ctrl = FullscreenController::new(sample_playback());
        let win = Rect::new(100, 200, 800, 600);
        let monitors = vec![Rect::new(0, 0, 1920, 1080)];
        ctrl.enter_fullscreen(win, &monitors);
        assert!(ctrl.is_fullscreen());
        assert_eq!(ctrl.saved_rect, Some(win));
    }

    #[test]
    fn bl2862_exit_fullscreen_restores_rect() {
        let mut ctrl = FullscreenController::new(sample_playback());
        let win = Rect::new(100, 200, 800, 600);
        let monitors = vec![Rect::new(0, 0, 1920, 1080)];
        ctrl.enter_fullscreen(win, &monitors);
        let restored = ctrl.exit_fullscreen();
        assert_eq!(restored, Some(win));
        assert!(!ctrl.is_fullscreen());
    }

    #[test]
    fn bl2862_exit_when_not_fullscreen_returns_none() {
        let mut ctrl = FullscreenController::new(sample_playback());
        assert_eq!(ctrl.exit_fullscreen(), None);
    }

    #[test]
    fn bl2862_cursor_hidden_after_idle_threshold() {
        let mut ctrl = FullscreenController::new(sample_playback());
        let win = Rect::new(0, 0, 800, 600);
        let monitors = vec![Rect::new(0, 0, 1920, 1080)];
        ctrl.enter_fullscreen(win, &monitors);
        assert!(ctrl.is_cursor_visible());
        // Tick just below threshold
        ctrl.tick_cursor_idle(1499);
        assert!(ctrl.is_cursor_visible());
        // Tick over threshold
        ctrl.tick_cursor_idle(1);
        assert!(!ctrl.is_cursor_visible(), "BL2862: cursor must hide after 1500 ms idle");
    }

    #[test]
    fn bl2862_cursor_motion_reveals_and_resets_timer() {
        let mut ctrl = FullscreenController::new(sample_playback());
        let win = Rect::new(0, 0, 800, 600);
        let monitors = vec![Rect::new(0, 0, 1920, 1080)];
        ctrl.enter_fullscreen(win, &monitors);
        ctrl.tick_cursor_idle(2000);
        assert!(!ctrl.is_cursor_visible());
        ctrl.on_cursor_motion();
        assert!(ctrl.is_cursor_visible());
        assert_eq!(ctrl.cursor_idle_ms, 0);
    }

    #[test]
    fn bl2862_cursor_auto_hide_only_in_fullscreen() {
        let mut ctrl = FullscreenController::new(sample_playback());
        // Not in fullscreen — tick should not hide cursor
        ctrl.tick_cursor_idle(5000);
        assert!(ctrl.is_cursor_visible());
    }

    #[test]
    fn bl2862_playback_state_preserved_across_transition() {
        let playback = PlaybackState::new(45_000, true);
        let mut ctrl = FullscreenController::new(playback.clone());
        let win = Rect::new(0, 0, 800, 600);
        let monitors = vec![Rect::new(0, 0, 1920, 1080)];
        ctrl.enter_fullscreen(win, &monitors);
        assert_eq!(ctrl.playback.position_ms, 45_000);
        assert!(ctrl.playback.subtitles_enabled);
        ctrl.exit_fullscreen();
        assert_eq!(ctrl.playback.position_ms, 45_000);
        assert!(ctrl.playback.subtitles_enabled);
    }

    #[test]
    fn bl2862_multi_monitor_selects_majority_overlap() {
        let window = Rect::new(1600, 0, 800, 600);
        let primary = Rect::new(0, 0, 1920, 1080);
        let secondary = Rect::new(1920, 0, 1920, 1080);
        let monitors = vec![primary, secondary];
        // Window overlaps primary by 320×600 and secondary by 480×600
        let target = select_target_monitor(&window, &monitors);
        assert_eq!(target, Some(secondary), "BL2862: must target monitor with majority overlap");
    }

    #[test]
    fn bl2862_multi_monitor_single_display() {
        let window = Rect::new(100, 100, 800, 600);
        let monitor = Rect::new(0, 0, 1920, 1080);
        let target = select_target_monitor(&window, &[monitor]);
        assert_eq!(target, Some(monitor));
    }

    #[test]
    fn bl2862_multi_monitor_no_overlap_falls_back_to_first() {
        let window = Rect::new(5000, 5000, 100, 100);
        let m1 = Rect::new(0, 0, 1920, 1080);
        let m2 = Rect::new(1920, 0, 1920, 1080);
        let target = select_target_monitor(&window, &[m1, m2]);
        assert_eq!(target, Some(m1), "BL2862: no overlap must fall back to first monitor");
    }

    #[test]
    fn bl2862_multi_monitor_empty_list() {
        let window = Rect::new(0, 0, 800, 600);
        let target = select_target_monitor(&window, &[]);
        assert_eq!(target, None);
    }

    #[test]
    fn bl2862_restore_within_tolerance_exact() {
        let original = Rect::new(100, 200, 800, 600);
        let restored = Rect::new(100, 200, 800, 600);
        assert!(is_restore_within_tolerance(&original, &restored));
    }

    #[test]
    fn bl2862_restore_within_tolerance_2px_drift() {
        let original = Rect::new(100, 200, 800, 600);
        let restored = Rect::new(102, 198, 800, 600);
        assert!(is_restore_within_tolerance(&original, &restored));
    }

    #[test]
    fn bl2862_restore_outside_tolerance_3px_drift() {
        let original = Rect::new(100, 200, 800, 600);
        let restored = Rect::new(103, 200, 800, 600);
        assert!(!is_restore_within_tolerance(&original, &restored));
    }

    #[test]
    fn bl2862_restore_size_mismatch_fails() {
        let original = Rect::new(100, 200, 800, 600);
        let restored = Rect::new(100, 200, 801, 600);
        assert!(!is_restore_within_tolerance(&original, &restored));
    }

    #[test]
    fn bl2862_rect_intersection_area() {
        let a = Rect::new(0, 0, 100, 100);
        let b = Rect::new(50, 50, 100, 100);
        assert_eq!(a.intersection_area(&b), 50 * 50);
    }

    #[test]
    fn bl2862_rect_no_intersection() {
        let a = Rect::new(0, 0, 100, 100);
        let b = Rect::new(200, 200, 100, 100);
        assert_eq!(a.intersection_area(&b), 0);
    }
}