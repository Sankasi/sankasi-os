//! BL2862: Fullscreen state machine for the media player.
//!
//! F11 or double-click enters fullscreen with a 220 ms crossfade (fluid.md §3.2).
//! Cursor is hidden after 1.5 s of idle and revealed on motion. Escape exits
//! fullscreen with a matching 220 ms crossfade. Fullscreen preserves playback
//! position and subtitle state across transitions. Multi-monitor: fullscreen
//! targets the display containing the majority of the window area at toggle time.

use std::time::{Duration, Instant};

/// Crossfade duration for entering and exiting fullscreen (fluid.md §3.2).
// BL4161: base duration per look-and-feel §9 (was 200 in BL2862).
pub const CROSSFADE_DURATION_MS: u64 = 220;

/// Cursor auto-hide delay after last motion event while in fullscreen.
pub const CURSOR_HIDE_DELAY_MS: u64 = 1500;

/// BL4162: cursor visibility fade duration (look-and-feel §9 "fast" = 140 ms standard ease).
pub const CURSOR_FADE_DURATION_MS: u64 = 140;

/// Input events that can trigger fullscreen transitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FullscreenTrigger {
    /// F11 key press.
    F11,
    /// Double-click on the video area.
    DoubleClick,
    /// Escape key press (exit only).
    Escape,
}

/// Identifies which monitor to target for fullscreen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonitorId(pub u32);

/// Geometry of a single monitor output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorGeometry {
    /// Unique monitor identifier.
    pub id: MonitorId,
    /// X offset of this monitor's top-left corner in global coordinates.
    pub x: i32,
    /// Y offset of this monitor's top-left corner in global coordinates.
    pub y: i32,
    /// Width in logical pixels.
    pub width: u32,
    /// Height in logical pixels.
    pub height: u32,
}

impl MonitorGeometry {
    /// Compute the overlap area between this monitor and a window rectangle.
    /// Returns 0 if there is no overlap.
    pub fn overlap_area(&self, wx: i32, wy: i32, ww: u32, wh: u32) -> u64 {
        let mx1 = self.x as i64;
        let my1 = self.y as i64;
        let mx2 = mx1 + self.width as i64;
        let my2 = my1 + self.height as i64;

        let wx1 = wx as i64;
        let wy1 = wy as i64;
        let wx2 = wx1 + ww as i64;
        let wy2 = wy1 + wh as i64;

        let ox = (mx2.min(wx2) - mx1.max(wx1)).max(0);
        let oy = (my2.min(wy2) - my1.max(wy1)).max(0);
        (ox * oy) as u64
    }
}

/// Select the monitor that contains the majority of the window area.
/// Returns `None` if no monitors are provided or the window has zero area.
pub fn select_fullscreen_monitor(
    monitors: &[MonitorGeometry],
    window_x: i32,
    window_y: i32,
    window_w: u32,
    window_h: u32,
) -> Option<MonitorId> {
    if window_w == 0 || window_h == 0 || monitors.is_empty() {
        return None;
    }
    monitors
        .iter()
        .max_by_key(|m| m.overlap_area(window_x, window_y, window_w, window_h))
        .map(|m| m.id)
}

/// Playback state preserved across fullscreen transitions.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackState {
    /// Current playback position in seconds.
    pub position_secs: f64,
    /// Whether subtitles are currently enabled.
    pub subtitles_enabled: bool,
    /// Active subtitle track index (if any).
    pub subtitle_track: Option<usize>,
}

/// The current fullscreen state of the media player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FullscreenMode {
    /// Windowed mode (normal).
    Windowed,
    /// Currently transitioning into fullscreen (crossfade in progress).
    Entering,
    /// Fully fullscreen.
    Fullscreen,
    /// Currently transitioning out of fullscreen (crossfade in progress).
    Exiting,
}

/// Manages fullscreen state, cursor visibility, and transition timing.
#[derive(Debug)]
pub struct FullscreenController {
    /// Current fullscreen mode.
    mode: FullscreenMode,
    /// When the current transition started (Entering or Exiting).
    transition_start: Option<Instant>,
    /// Target monitor for fullscreen.
    target_monitor: Option<MonitorId>,
    /// Last cursor motion timestamp while in fullscreen.
    last_cursor_motion: Option<Instant>,
    /// Whether the cursor is currently visible (target state).
    cursor_visible: bool,
    /// BL4162: current cursor opacity [0.0, 1.0], animated over CURSOR_FADE_DURATION_MS.
    cursor_opacity: f32,
    /// When the current cursor fade started.
    cursor_fade_start: Option<Instant>,
    /// Target opacity for the current cursor fade (0.0 hiding, 1.0 showing).
    cursor_fade_target: f32,
    /// Playback state snapshot taken when entering fullscreen.
    saved_playback: Option<PlaybackState>,
}

impl FullscreenController {
    /// Create a new controller in windowed mode with cursor visible.
    pub fn new() -> Self {
        Self {
            mode: FullscreenMode::Windowed,
            transition_start: None,
            target_monitor: None,
            last_cursor_motion: None,
            cursor_visible: true,
            cursor_opacity: 1.0,
            cursor_fade_start: None,
            cursor_fade_target: 1.0,
            saved_playback: None,
        }
    }

    /// Current fullscreen mode.
    pub fn mode(&self) -> &FullscreenMode {
        &self.mode
    }

    /// Whether the player is fully fullscreen (not transitioning).
    pub fn is_fullscreen(&self) -> bool {
        self.mode == FullscreenMode::Fullscreen
    }

    /// Whether a crossfade transition is currently in progress.
    pub fn is_transitioning(&self) -> bool {
        matches!(self.mode, FullscreenMode::Entering | FullscreenMode::Exiting)
    }

    /// Whether the cursor should be visible right now (opacity > 0).
    pub fn is_cursor_visible(&self) -> bool {
        self.cursor_opacity > 0.0
    }

    /// BL4162: current cursor opacity [0.0, 1.0] for rendering with fade transition.
    pub fn cursor_opacity(&self) -> f32 {
        self.cursor_opacity
    }

    /// The target monitor for fullscreen, if set.
    pub fn target_monitor(&self) -> Option<MonitorId> {
        self.target_monitor
    }

    /// Saved playback state from when fullscreen was entered.
    pub fn saved_playback(&self) -> Option<&PlaybackState> {
        self.saved_playback.as_ref()
    }

    /// Attempt to enter fullscreen. Returns `true` if the transition started.
    ///
    /// `monitors`: available monitor geometries.
    /// `window_x/y/w/h`: current window rectangle in global coordinates.
    /// `playback`: current playback state to preserve.
    pub fn enter_fullscreen(
        &mut self,
        monitors: &[MonitorGeometry],
        window_x: i32,
        window_y: i32,
        window_w: u32,
        window_h: u32,
        playback: PlaybackState,
    ) -> bool {
        if self.mode != FullscreenMode::Windowed {
            return false;
        }
        let target = select_fullscreen_monitor(monitors, window_x, window_y, window_w, window_h);
        if target.is_none() && !monitors.is_empty() {
            // Monitors exist but window has zero area — still allow with first monitor.
            self.target_monitor = monitors.first().map(|m| m.id);
        } else {
            self.target_monitor = target;
        }
        self.mode = FullscreenMode::Entering;
        self.transition_start = Some(Instant::now());
        self.last_cursor_motion = Some(Instant::now());
        // BL4162: cursor fades in from current opacity on enter.
        self.cursor_visible = true;
        self.cursor_fade_target = 1.0;
        self.cursor_fade_start = Some(Instant::now());
        self.saved_playback = Some(playback);
        true
    }

    /// Attempt to exit fullscreen. Returns `true` if the transition started.
    pub fn exit_fullscreen(&mut self) -> bool {
        if self.mode != FullscreenMode::Fullscreen {
            return false;
        }
        self.mode = FullscreenMode::Exiting;
        self.transition_start = Some(Instant::now());
        // BL4162: cursor fades in on exit (becomes visible again).
        self.cursor_visible = true;
        self.cursor_fade_target = 1.0;
        self.cursor_fade_start = Some(Instant::now());
        true
    }

    /// Handle an input trigger. Returns `true` if the trigger caused a state change.
    pub fn handle_trigger(
        &mut self,
        trigger: FullscreenTrigger,
        monitors: &[MonitorGeometry],
        window_x: i32,
        window_y: i32,
        window_w: u32,
        window_h: u32,
        playback: PlaybackState,
    ) -> bool {
        match trigger {
            FullscreenTrigger::F11 | FullscreenTrigger::DoubleClick => {
                match self.mode {
                    FullscreenMode::Windowed => {
                        self.enter_fullscreen(monitors, window_x, window_y, window_w, window_h, playback)
                    }
                    FullscreenMode::Fullscreen => self.exit_fullscreen(),
                    // Ignore triggers during transitions.
                    _ => false,
                }
            }
            FullscreenTrigger::Escape => {
                if self.mode == FullscreenMode::Fullscreen {
                    self.exit_fullscreen()
                } else {
                    false
                }
            }
        }
    }

    /// Notify the controller of cursor motion. Reveals the cursor and resets
    /// the auto-hide timer. Only effective while in fullscreen or transitioning.
    pub fn on_cursor_motion(&mut self) {
        if matches!(
            self.mode,
            FullscreenMode::Fullscreen | FullscreenMode::Entering | FullscreenMode::Exiting
        ) {
            self.last_cursor_motion = Some(Instant::now());
            // BL4162: start fade-in if not already fully visible.
            if self.cursor_fade_target != 1.0 || self.cursor_opacity < 1.0 {
                self.cursor_visible = true;
                self.cursor_fade_target = 1.0;
                self.cursor_fade_start = Some(Instant::now());
            }
        }
    }

    /// Advance the state machine based on elapsed time. Call once per frame.
    ///
    /// Completes transitions when the crossfade duration elapses, and hides
    /// the cursor after the idle timeout in fullscreen.
    pub fn tick(&mut self) {
        let now = Instant::now();

        // Complete entering transition.
        if self.mode == FullscreenMode::Entering {
            if let Some(start) = self.transition_start {
                if now.duration_since(start) >= Duration::from_millis(CROSSFADE_DURATION_MS) {
                    self.mode = FullscreenMode::Fullscreen;
                    self.transition_start = None;
                    // Reset cursor idle timer at transition completion.
                    self.last_cursor_motion = Some(now);
                    self.cursor_visible = true;
                }
            }
        }

        // Complete exiting transition.
        if self.mode == FullscreenMode::Exiting {
            if let Some(start) = self.transition_start {
                if now.duration_since(start) >= Duration::from_millis(CROSSFADE_DURATION_MS) {
                    self.mode = FullscreenMode::Windowed;
                    self.transition_start = None;
                    self.target_monitor = None;
                    self.cursor_visible = true;
                    self.last_cursor_motion = None;
                    // Playback state is preserved — caller reads saved_playback()
                    // to restore position/subtitles after exit.
                }
            }
        }

        // BL4162: auto-hide cursor after idle timeout — start fade-out instead of snap.
        if self.mode == FullscreenMode::Fullscreen && self.cursor_visible {
            if let Some(last) = self.last_cursor_motion {
                if now.duration_since(last) >= Duration::from_millis(CURSOR_HIDE_DELAY_MS) {
                    // Start fade-out if not already fading out.
                    if self.cursor_fade_target != 0.0 {
                        self.cursor_visible = false;
                        self.cursor_fade_target = 0.0;
                        self.cursor_fade_start = Some(now);
                    }
                }
            }
        }

        // BL4162: advance cursor opacity toward fade target over CURSOR_FADE_DURATION_MS.
        if let Some(fade_start) = self.cursor_fade_start {
            let elapsed_ms = now.duration_since(fade_start).as_millis() as u64;
            let t = (elapsed_ms as f32 / CURSOR_FADE_DURATION_MS as f32).min(1.0);
            // Standard ease approximation: smoothstep for look-and-feel §9 "fast".
            let eased = t * t * (3.0 - 2.0 * t);
            let prev_opacity = self.cursor_opacity;
            self.cursor_opacity = prev_opacity + (self.cursor_fade_target - prev_opacity) * eased;
            if elapsed_ms >= CURSOR_FADE_DURATION_MS {
                self.cursor_opacity = self.cursor_fade_target;
                self.cursor_fade_start = None;
            }
        }
    }

    /// Retrieve and clear the saved playback state. Used after exiting
    /// fullscreen to restore position and subtitle state.
    pub fn take_saved_playback(&mut self) -> Option<PlaybackState> {
        self.saved_playback.take()
    }
}

impl Default for FullscreenController {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// BL2862 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2862_tests {
    use super::*;

    fn test_monitors() -> Vec<MonitorGeometry> {
        vec![
            MonitorGeometry {
                id: MonitorId(0),
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            MonitorGeometry {
                id: MonitorId(1),
                x: 1920,
                y: 0,
                width: 2560,
                height: 1440,
            },
        ]
    }

    fn test_playback() -> PlaybackState {
        PlaybackState {
            position_secs: 123.456,
            subtitles_enabled: true,
            subtitle_track: Some(1),
        }
    }

    #[test]
    fn bl2862_timing_constants_match_spec() {
        // BL4161: updated from 200 to 220 ms (base duration per look-and-feel §9).
        assert_eq!(
            CROSSFADE_DURATION_MS, 220,
            "BL4161: crossfade must be 220 ms base per look-and-feel §9"
        );
        assert_eq!(
            CURSOR_HIDE_DELAY_MS, 1500,
            "BL2862: cursor auto-hide must be 1.5 s idle"
        );
    }

    /// BL4161: crossfade duration is exactly 220 ms (base per look-and-feel §9).
    #[test]
    fn bl4161_crossfade_duration_is_220ms_base() {
        assert_eq!(
            CROSSFADE_DURATION_MS, 220,
            "BL4161: crossfade must be 220 ms base per look-and-feel §9"
        );
    }

    #[test]
    fn bl2862_initial_state_is_windowed_with_cursor_visible() {
        let ctrl = FullscreenController::new();
        assert_eq!(*ctrl.mode(), FullscreenMode::Windowed);
        assert!(!ctrl.is_fullscreen());
        assert!(!ctrl.is_transitioning());
        assert!(ctrl.is_cursor_visible());
        assert!(ctrl.target_monitor().is_none());
        assert!(ctrl.saved_playback().is_none());
    }

    #[test]
    fn bl2862_enter_fullscreen_starts_transition() {
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();
        let ok = ctrl.enter_fullscreen(&monitors, 100, 100, 800, 600, test_playback());
        assert!(ok, "enter_fullscreen must succeed from windowed");
        assert_eq!(*ctrl.mode(), FullscreenMode::Entering);
        assert!(ctrl.is_transitioning());
        assert!(ctrl.target_monitor().is_some());
        assert!(ctrl.saved_playback().is_some());
    }

    #[test]
    fn bl2862_enter_fullscreen_fails_when_already_fullscreen() {
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();
        ctrl.enter_fullscreen(&monitors, 0, 0, 800, 600, test_playback());
        // Simulate transition completion.
        ctrl.mode = FullscreenMode::Fullscreen;
        ctrl.transition_start = None;

        let ok = ctrl.enter_fullscreen(&monitors, 0, 0, 800, 600, test_playback());
        assert!(!ok, "enter_fullscreen must fail when already fullscreen");
    }

    #[test]
    fn bl2862_exit_fullscreen_starts_transition() {
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();
        ctrl.enter_fullscreen(&monitors, 0, 0, 800, 600, test_playback());
        ctrl.mode = FullscreenMode::Fullscreen;
        ctrl.transition_start = None;

        let ok = ctrl.exit_fullscreen();
        assert!(ok, "exit_fullscreen must succeed from fullscreen");
        assert_eq!(*ctrl.mode(), FullscreenMode::Exiting);
        assert!(ctrl.is_transitioning());
    }

    #[test]
    fn bl2862_exit_fullscreen_fails_when_windowed() {
        let mut ctrl = FullscreenController::new();
        let ok = ctrl.exit_fullscreen();
        assert!(!ok, "exit_fullscreen must fail when windowed");
    }

    #[test]
    fn bl2862_escape_exits_fullscreen_only() {
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();

        // Escape in windowed does nothing.
        assert!(!ctrl.handle_trigger(
            FullscreenTrigger::Escape,
            &monitors,
            0,
            0,
            800,
            600,
            test_playback()
        ));

        // Enter fullscreen, then escape exits.
        ctrl.enter_fullscreen(&monitors, 0, 0, 800, 600, test_playback());
        ctrl.mode = FullscreenMode::Fullscreen;
        ctrl.transition_start = None;

        assert!(ctrl.handle_trigger(
            FullscreenTrigger::Escape,
            &monitors,
            0,
            0,
            800,
            600,
            test_playback()
        ));
        assert_eq!(*ctrl.mode(), FullscreenMode::Exiting);
    }

    #[test]
    fn bl2862_f11_toggles_fullscreen() {
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();
        let pb = test_playback();

        // F11 enters.
        assert!(ctrl.handle_trigger(FullscreenTrigger::F11, &monitors, 0, 0, 800, 600, pb.clone()));
        assert_eq!(*ctrl.mode(), FullscreenMode::Entering);

        // Complete transition.
        ctrl.mode = FullscreenMode::Fullscreen;
        ctrl.transition_start = None;

        // F11 exits.
        assert!(ctrl.handle_trigger(FullscreenTrigger::F11, &monitors, 0, 0, 800, 600, pb));
        assert_eq!(*ctrl.mode(), FullscreenMode::Exiting);
    }

    #[test]
    fn bl2862_double_click_toggles_fullscreen() {
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();
        let pb = test_playback();

        assert!(ctrl.handle_trigger(
            FullscreenTrigger::DoubleClick,
            &monitors,
            0,
            0,
            800,
            600,
            pb.clone()
        ));
        assert_eq!(*ctrl.mode(), FullscreenMode::Entering);

        ctrl.mode = FullscreenMode::Fullscreen;
        ctrl.transition_start = None;

        assert!(ctrl.handle_trigger(
            FullscreenTrigger::DoubleClick,
            &monitors,
            0,
            0,
            800,
            600,
            pb
        ));
        assert_eq!(*ctrl.mode(), FullscreenMode::Exiting);
    }

    #[test]
    fn bl2862_triggers_ignored_during_transition() {
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();
        ctrl.enter_fullscreen(&monitors, 0, 0, 800, 600, test_playback());
        // Now in Entering state.
        assert!(!ctrl.handle_trigger(
            FullscreenTrigger::F11,
            &monitors,
            0,
            0,
            800,
            600,
            test_playback()
        ));
        assert!(!ctrl.handle_trigger(
            FullscreenTrigger::DoubleClick,
            &monitors,
            0,
            0,
            800,
            600,
            test_playback()
        ));
        assert!(!ctrl.handle_trigger(
            FullscreenTrigger::Escape,
            &monitors,
            0,
            0,
            800,
            600,
            test_playback()
        ));
    }

    #[test]
    fn bl2862_multi_monitor_selects_majority_overlap() {
        let monitors = test_monitors();
        // Window mostly on monitor 1 (secondary): x=2000, w=800 → 720 px overlap with mon1 vs 0 with mon0.
        let target = select_fullscreen_monitor(&monitors, 2000, 100, 800, 600);
        assert_eq!(target, Some(MonitorId(1)), "must target secondary monitor");

        // Window mostly on monitor 0 (primary): x=100, w=800 → all on mon0.
        let target = select_fullscreen_monitor(&monitors, 100, 100, 800, 600);
        assert_eq!(target, Some(MonitorId(0)), "must target primary monitor");
    }

    #[test]
    fn bl2862_multi_monitor_straddling_picks_larger_overlap() {
        let monitors = test_monitors();
        // Window straddles both: x=1600, w=800 → 320 px on mon0, 480 px on mon1.
        let target = select_fullscreen_monitor(&monitors, 1600, 100, 800, 600);
        assert_eq!(
            target,
            Some(MonitorId(1)),
            "must target monitor with larger overlap"
        );
    }

    #[test]
    fn bl2862_select_monitor_returns_none_for_zero_window() {
        let monitors = test_monitors();
        assert_eq!(select_fullscreen_monitor(&monitors, 0, 0, 0, 600), None);
        assert_eq!(select_fullscreen_monitor(&monitors, 0, 0, 800, 0), None);
    }

    #[test]
    fn bl2862_select_monitor_returns_none_for_empty_monitors() {
        assert_eq!(select_fullscreen_monitor(&[], 0, 0, 800, 600), None);
    }

    #[test]
    fn bl2862_cursor_motion_reveals_cursor_in_fullscreen() {
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();
        ctrl.enter_fullscreen(&monitors, 0, 0, 800, 600, test_playback());
        ctrl.mode = FullscreenMode::Fullscreen;
        ctrl.transition_start = None;
        ctrl.cursor_visible = false;

        ctrl.on_cursor_motion();
        assert!(ctrl.is_cursor_visible(), "cursor must be revealed on motion");
    }

    #[test]
    fn bl2862_cursor_motion_ignored_in_windowed() {
        let mut ctrl = FullscreenController::new();
        ctrl.cursor_visible = false;
        // BL4162 made visibility the fading opacity: a hidden cursor is opacity 0 with a fade target of 0
        ctrl.cursor_opacity = 0.0;
        ctrl.cursor_fade_target = 0.0;
        ctrl.on_cursor_motion();
        // In windowed mode, cursor visibility is managed by the window system,
        // not the fullscreen controller. The controller should not change it.
        assert!(
            !ctrl.is_cursor_visible(),
            "cursor motion must not affect visibility in windowed mode"
        );
    }

    #[test]
    fn bl2862_tick_completes_entering_transition() {
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();
        ctrl.enter_fullscreen(&monitors, 0, 0, 800, 600, test_playback());
        // Backdate transition start to simulate elapsed time.
        ctrl.transition_start = Some(Instant::now() - Duration::from_millis(CROSSFADE_DURATION_MS));

        ctrl.tick();
        assert_eq!(
            *ctrl.mode(),
            FullscreenMode::Fullscreen,
            "transition must complete after crossfade duration"
        );
        assert!(!ctrl.is_transitioning());
    }

    #[test]
    fn bl2862_tick_completes_exiting_transition() {
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();
        ctrl.enter_fullscreen(&monitors, 0, 0, 800, 600, test_playback());
        ctrl.mode = FullscreenMode::Fullscreen;
        ctrl.transition_start = None;
        ctrl.exit_fullscreen();
        ctrl.transition_start = Some(Instant::now() - Duration::from_millis(CROSSFADE_DURATION_MS));

        ctrl.tick();
        assert_eq!(
            *ctrl.mode(),
            FullscreenMode::Windowed,
            "exit transition must complete after crossfade duration"
        );
        assert!(ctrl.target_monitor().is_none(), "target cleared after exit");
    }

    /// Verification batch 50 (BL4161): the behaviour at the 200 ms the row replaced: enter and exit are both still crossfading 210 ms in
    /// (the old duration would have finished) and finished by 225 ms.
    #[test]
    fn bl4161_entering_and_exiting_are_still_crossfading_at_210_ms_and_done_by_225_ms() {
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();
        ctrl.enter_fullscreen(&monitors, 0, 0, 800, 600, test_playback());
        ctrl.transition_start = Some(Instant::now() - Duration::from_millis(210));
        ctrl.tick();
        assert_eq!(*ctrl.mode(), FullscreenMode::Entering, "210 ms in: still entering (it is 220 ms, not 200)");
        assert!(ctrl.is_transitioning());
        ctrl.transition_start = Some(Instant::now() - Duration::from_millis(225));
        ctrl.tick();
        assert_eq!(*ctrl.mode(), FullscreenMode::Fullscreen, "225 ms in: entered");
        assert!(ctrl.exit_fullscreen());
        ctrl.transition_start = Some(Instant::now() - Duration::from_millis(210));
        ctrl.tick();
        assert_eq!(*ctrl.mode(), FullscreenMode::Exiting, "210 ms in: still exiting");
        ctrl.transition_start = Some(Instant::now() - Duration::from_millis(225));
        ctrl.tick();
        assert_eq!(*ctrl.mode(), FullscreenMode::Windowed, "225 ms in: windowed again");
    }

    #[test]
    fn bl2862_tick_does_not_complete_transition_early() {
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();
        ctrl.enter_fullscreen(&monitors, 0, 0, 800, 600, test_playback());
        // Transition just started — should still be Entering.
        ctrl.tick();
        assert_eq!(
            *ctrl.mode(),
            FullscreenMode::Entering,
            "transition must not complete before crossfade duration"
        );
    }

    #[test]
    fn bl2862_playback_state_preserved_across_fullscreen_cycle() {
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();
        let pb = PlaybackState {
            position_secs: 456.789,
            subtitles_enabled: true,
            subtitle_track: Some(2),
        };

        ctrl.enter_fullscreen(&monitors, 0, 0, 800, 600, pb.clone());
        assert_eq!(ctrl.saved_playback(), Some(&pb));

        // Complete enter, then exit.
        ctrl.mode = FullscreenMode::Fullscreen;
        ctrl.transition_start = None;
        ctrl.exit_fullscreen();
        ctrl.mode = FullscreenMode::Windowed;
        ctrl.transition_start = None;

        let restored = ctrl.take_saved_playback();
        assert_eq!(
            restored,
            Some(pb),
            "BL2862: playback position and subtitle state must survive fullscreen cycle"
        );
        // After take, saved state is cleared.
        assert!(ctrl.saved_playback().is_none());
    }

    #[test]
    fn bl2862_secondary_monitor_fullscreen_cursor_stays_hidden_on_primary_motion() {
        // Simulate: enter fullscreen on secondary monitor, then receive cursor
        // motion events that would be on the primary monitor. The controller
        // only tracks motion timestamps — it does not know which monitor the
        // cursor is on. The compositor is responsible for filtering motion
        // events to the target monitor. This test verifies the controller's
        // contract: cursor stays hidden when no motion is reported.
        let mut ctrl = FullscreenController::new();
        let monitors = test_monitors();
        ctrl.enter_fullscreen(&monitors, 2000, 100, 800, 600, test_playback());
        assert_eq!(ctrl.target_monitor(), Some(MonitorId(1)));

        // Complete transition.
        ctrl.mode = FullscreenMode::Fullscreen;
        ctrl.transition_start = None;
        ctrl.last_cursor_motion = Some(Instant::now() - Duration::from_millis(CURSOR_HIDE_DELAY_MS + 100));
        ctrl.cursor_visible = false;
        // BL4162: hidden means opacity 0 (visibility is the fading opacity)
        ctrl.cursor_opacity = 0.0;
        ctrl.cursor_fade_target = 0.0;

        // No on_cursor_motion() called — cursor stays hidden.
        ctrl.tick();
        assert!(
            !ctrl.is_cursor_visible(),
            "BL2862: cursor must stay hidden when no motion on target monitor"
        );
    }

    #[test]
    fn bl2862_overlap_area_computation() {
        let mon = MonitorGeometry {
            id: MonitorId(0),
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        // Fully inside.
        assert_eq!(mon.overlap_area(100, 100, 800, 600), 800 * 600);
        // Partially outside right edge.
        assert_eq!(mon.overlap_area(1800, 0, 200, 100), 120 * 100);
        // No overlap.
        assert_eq!(mon.overlap_area(2000, 0, 100, 100), 0);
        // Zero-size window.
        assert_eq!(mon.overlap_area(100, 100, 0, 100), 0);
    }

    #[test]
    fn bl2862_default_trait_matches_new() {
        let a = FullscreenController::new();
        let b = FullscreenController::default();
        assert_eq!(*a.mode(), *b.mode());
        assert_eq!(a.is_cursor_visible(), b.is_cursor_visible());
        assert_eq!(a.target_monitor(), b.target_monitor());
    }
}