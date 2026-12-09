//! BL2868: Camera preview with letterbox padding, adaptive framerate,
//! resolution selection, and permission-denied state.
//!
//! Preview fills the window content area with `surface_glass` letterbox
//! padding when the camera aspect ratio does not match the window. Framerate
//! targets 30 fps and drops gracefully to 15 fps under load without freezing.
//! Resolution selector offers native + 1080p + 720p. Permission denied shows
//! an illustration and a "Grant camera access in Settings" link.
//!
//! BL2871: Camera self-timer with countdown display, audible tick, and
//! shutter ring indicator. Timer options: 3 s / 10 s / off. Countdown shown
//! as large numeral (96 px) centred with 1 Hz pulse animation. Audible tick
//! each second (toggleable). Timer resets on mode switch or capture completion.
//! Visual indicator ring around shutter shrinks linearly over countdown period.
//!
//! BL2869: Camera photo capture — shutter button 64×64 px, JPEG quality 92,
//! RAW/DNG support, file naming YYYY-MM-DD/IMG_YYYYMMDD_HHMMSS, capture sound
//! toggle, post-capture thumbnail 80×80 px for 3 s with tap-to-review.

/// BL2869: Photo capture model — shutter, file paths, sound, thumbnail.
pub mod bl2869_capture;

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Maximum time from camera open to first preview frame rendered (ms).
pub const PREVIEW_START_BUDGET_MS: u64 = 500;

/// Target framerate under normal conditions.
pub const TARGET_FPS_NORMAL: u32 = 30;

/// Minimum acceptable framerate under CPU load — never drop below this.
pub const MIN_FPS_UNDER_LOAD: u32 = 15;

/// Frame interval for normal operation (µs).
pub const FRAME_INTERVAL_NORMAL_US: u64 = 1_000_000 / TARGET_FPS_NORMAL as u64;

/// Frame interval when throttled (µs).
pub const FRAME_INTERVAL_THROTTLED_US: u64 = 1_000_000 / MIN_FPS_UNDER_LOAD as u64;

/// Number of consecutive slow frames before dropping to throttled rate.
pub const SLOW_FRAME_THRESHOLD: u32 = 5;

/// Number of consecutive on-time frames before recovering to normal rate.
pub const RECOVERY_FRAME_THRESHOLD: u32 = 10;

// ---------------------------------------------------------------------------
// Resolution
// ---------------------------------------------------------------------------

/// A camera capture resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

impl Resolution {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// Human-readable label (e.g. "1920×1080").
    pub fn label(&self) -> String {
        format!("{}×{}", self.width, self.height)
    }

    /// Aspect ratio as width / height.
    pub fn aspect_ratio(&self) -> f64 {
        if self.height == 0 {
            return 0.0;
        }
        self.width as f64 / self.height as f64
    }
}

/// Standard resolutions offered by the selector.
/// Native is always first; 1080p and 720p follow.
pub const STANDARD_RESOLUTIONS: [Resolution; 2] = [
    Resolution::new(1920, 1080),
    Resolution::new(1280, 720),
];

/// Build the full resolution list: native + standard options.
/// Deduplicates if native matches a standard resolution.
pub fn available_resolutions(native: Resolution) -> Vec<Resolution> {
    let mut list = vec![native];
    for r in &STANDARD_RESOLUTIONS {
        if *r != native {
            list.push(*r);
        }
    }
    list
}

// ---------------------------------------------------------------------------
// Letterbox geometry
// ---------------------------------------------------------------------------

/// Computed letterbox layout for fitting a camera frame into a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LetterboxLayout {
    /// X offset of the camera frame within the window (px).
    pub x_offset: i32,
    /// Y offset of the camera frame within the window (px).
    pub y_offset: i32,
    /// Width of the camera frame after scaling (px).
    pub frame_width: u32,
    /// Height of the camera frame after scaling (px).
    pub frame_height: u32,
    /// Whether horizontal letterbox bars are present.
    pub has_horizontal_bars: bool,
    /// Whether vertical letterbox bars are present.
    pub has_vertical_bars: bool,
}

/// Compute contain-scale letterbox layout: scale the camera frame to fit
/// within the window while preserving aspect ratio, centring it and leaving
/// `surface_glass` padding on the mismatched axis.
pub fn compute_letterbox(
    camera: Resolution,
    window_width: u32,
    window_height: u32,
) -> LetterboxLayout {
    if camera.width == 0 || camera.height == 0 || window_width == 0 || window_height == 0 {
        return LetterboxLayout {
            x_offset: 0,
            y_offset: 0,
            frame_width: window_width,
            frame_height: window_height,
            has_horizontal_bars: false,
            has_vertical_bars: false,
        };
    }

    let scale_x = window_width as f64 / camera.width as f64;
    let scale_y = window_height as f64 / camera.height as f64;
    let scale = scale_x.min(scale_y);

    let frame_width = (camera.width as f64 * scale).round() as u32;
    let frame_height = (camera.height as f64 * scale).round() as u32;

    let x_offset = ((window_width as i32) - (frame_width as i32)) / 2;
    let y_offset = ((window_height as i32) - (frame_height as i32)) / 2;

    // Tolerance of 2 px for floating-point rounding.
    let has_horizontal_bars = y_offset > 2;
    let has_vertical_bars = x_offset > 2;

    LetterboxLayout {
        x_offset,
        y_offset,
        frame_width,
        frame_height,
        has_horizontal_bars,
        has_vertical_bars,
    }
}

// ---------------------------------------------------------------------------
// Framerate controller
// ---------------------------------------------------------------------------

/// Adaptive framerate state machine. Tracks frame timing and switches
/// between normal (30 fps) and throttled (15 fps) modes based on whether
/// frames are being delivered on time.
#[derive(Debug)]
pub struct FramerateController {
    /// Current target frame interval in microseconds.
    current_interval_us: u64,
    /// Consecutive frames that exceeded the normal interval.
    slow_streak: u32,
    /// Consecutive frames that met the normal interval.
    good_streak: u32,
    /// Whether we are currently in throttled mode.
    throttled: bool,
    /// Timestamp of the last frame.
    last_frame: Option<Instant>,
}

impl FramerateController {
    pub fn new() -> Self {
        Self {
            current_interval_us: FRAME_INTERVAL_NORMAL_US,
            slow_streak: 0,
            good_streak: 0,
            throttled: false,
            last_frame: None,
        }
    }

    /// Record a frame and return the recommended sleep duration until the
    /// next frame should be captured. Returns `None` for the very first frame.
    pub fn record_frame(&mut self, now: Instant) -> Option<Duration> {
        let prev = self.last_frame.replace(now)?;
        let elapsed = now.duration_since(prev);
        let elapsed_us = elapsed.as_micros() as u64;

        if elapsed_us > FRAME_INTERVAL_NORMAL_US + 1000 {
            // Frame was late relative to normal target.
            self.slow_streak += 1;
            self.good_streak = 0;
        } else {
            self.good_streak += 1;
            self.slow_streak = 0;
        }

        // Transition to throttled if enough consecutive slow frames.
        if !self.throttled && self.slow_streak >= SLOW_FRAME_THRESHOLD {
            self.throttled = true;
            self.current_interval_us = FRAME_INTERVAL_THROTTLED_US;
        }

        // Recover to normal if enough consecutive good frames while throttled.
        if self.throttled && self.good_streak >= RECOVERY_FRAME_THRESHOLD {
            self.throttled = false;
            self.current_interval_us = FRAME_INTERVAL_NORMAL_US;
        }

        Some(Duration::from_micros(self.current_interval_us))
    }

    /// Whether the controller is currently in throttled (15 fps) mode.
    pub fn is_throttled(&self) -> bool {
        self.throttled
    }

    /// Current target FPS.
    pub fn target_fps(&self) -> u32 {
        if self.throttled {
            MIN_FPS_UNDER_LOAD
        } else {
            TARGET_FPS_NORMAL
        }
    }
}

impl Default for FramerateController {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Permission denied state
// ---------------------------------------------------------------------------

/// Text shown on the permission-denied illustration overlay.
pub const PERMISSION_DENIED_MESSAGE: &str = "Camera access is required to use this app.";

/// Label for the button/link that opens Settings → Privacy.
pub const PERMISSION_DENIED_ACTION_LABEL: &str = "Grant camera access in Settings";

/// Settings URI scheme for opening the privacy/camera pane directly.
pub const SETTINGS_PRIVACY_URI: &str = "sankasi-settings://privacy-security";

/// The permission capability string used by the consent service.
pub const CAMERA_PERMISSION: &str = "camera.read";

// ---------------------------------------------------------------------------
// Preview start budget check
// ---------------------------------------------------------------------------

/// Validate that the preview started within the budget.
///
/// `open_time` is when the camera device was opened; `first_frame_time` is
/// when the first preview frame was rendered. Returns `true` if the elapsed
/// time is within `PREVIEW_START_BUDGET_MS`.
pub fn preview_within_budget(open_time: Instant, first_frame_time: Instant) -> bool {
    first_frame_time.duration_since(open_time) <= Duration::from_millis(PREVIEW_START_BUDGET_MS)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------


// ---------------------------------------------------------------------------
// BL2870: Video recording
// ---------------------------------------------------------------------------

/// Recording indicator red dot diameter (px).
pub const RECORDING_DOT_SIZE_PX: u32 = 12;

/// Recording indicator pulse frequency (Hz).
pub const RECORDING_DOT_PULSE_HZ: f64 = 1.0;

/// Maximum recording duration (seconds).
pub const MAX_RECORDING_DURATION_SECS: u64 = 30 * 60; // 30 minutes

/// Maximum recording file size (bytes). 4 GB.
pub const MAX_RECORDING_FILE_SIZE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Minimum adaptive bitrate (bps). 8 Mbps.
pub const MIN_BITRATE_BPS: u64 = 8_000_000;

/// Maximum adaptive bitrate (bps). 20 Mbps.
pub const MAX_BITRATE_BPS: u64 = 20_000_000;

/// Video codec: H.264 baseline profile.
pub const VIDEO_CODEC: &str = "h264_baseline";

/// Audio codec: AAC.
pub const AUDIO_CODEC: &str = "aac";

/// Container format: MP4.
pub const CONTAINER_FORMAT: &str = "mp4";

/// Stop button icon size (px) — same as shutter button.
pub const STOP_BUTTON_SIZE_PX: u32 = 64;

/// Filename prefix for video recordings.
pub const VIDEO_FILENAME_PREFIX: &str = "VID_";

/// Filename extension for video recordings.
pub const VIDEO_FILENAME_EXT: &str = ".mp4";

/// Generate a video filename from a timestamp.
/// Format: VID_YYYYMMDD_HHMMSS.mp4
pub fn video_filename(year: u32, month: u32, day: u32, hour: u32, min: u32, sec: u32) -> String {
    format!(
        "{}{:04}{:02}{:02}_{:02}{:02}{:02}{}",
        VIDEO_FILENAME_PREFIX, year, month, day, hour, min, sec, VIDEO_FILENAME_EXT
    )
}

/// Scene complexity level for adaptive bitrate selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneComplexity {
    /// Low motion, simple scene (e.g. talking head, static shot).
    Low,
    /// Moderate motion and detail.
    Medium,
    /// High motion, complex textures (e.g. sports, nature).
    High,
}

impl SceneComplexity {
    /// Map complexity to a target bitrate within the adaptive range.
    pub fn target_bitrate_bps(self) -> u64 {
        match self {
            SceneComplexity::Low => MIN_BITRATE_BPS,
            SceneComplexity::Medium => (MIN_BITRATE_BPS + MAX_BITRATE_BPS) / 2,
            SceneComplexity::High => MAX_BITRATE_BPS,
        }
    }
}

/// Compute adaptive bitrate based on estimated scene complexity score (0.0–1.0).
/// 0.0 maps to MIN_BITRATE_BPS, 1.0 maps to MAX_BITRATE_BPS.
pub fn adaptive_bitrate(complexity_score: f64) -> u64 {
    let clamped = complexity_score.clamp(0.0, 1.0);
    let range = MAX_BITRATE_BPS - MIN_BITRATE_BPS;
    MIN_BITRATE_BPS + (clamped * range as f64) as u64
}

/// Estimate file size in bytes for a given duration and bitrate.
pub fn estimated_file_size(duration_secs: u64, bitrate_bps: u64) -> u64 {
    // bitrate is bits per second; file size is bytes
    (bitrate_bps * duration_secs) / 8
}

/// Check whether recording should stop due to hitting a limit.
/// Returns Some(reason) if recording must stop, None if it can continue.
pub fn check_recording_limits(elapsed_secs: u64, current_file_size_bytes: u64) -> Option<StopReason> {
    if elapsed_secs >= MAX_RECORDING_DURATION_SECS {
        return Some(StopReason::MaxDuration);
    }
    if current_file_size_bytes >= MAX_RECORDING_FILE_SIZE_BYTES {
        return Some(StopReason::MaxFileSize);
    }
    None
}

/// Reason a recording stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    /// User pressed the stop button.
    UserStopped,
    /// Hit the 30-minute maximum duration.
    MaxDuration,
    /// Hit the 4 GB maximum file size.
    MaxFileSize,
}

/// Video recording state machine.
#[derive(Debug)]
pub struct RecordingState {
    /// Whether currently recording.
    pub recording: bool,
    /// When recording started.
    pub started_at: Option<Instant>,
    /// Elapsed recording time when last checked (for UI display).
    pub elapsed_secs: u64,
    /// Current file size estimate in bytes.
    pub current_file_size_bytes: u64,
    /// Current adaptive bitrate (bps).
    pub current_bitrate_bps: u64,
    /// Why the recording stopped (if applicable).
    pub stop_reason: Option<StopReason>,
    /// Number of frames captured during this recording.
    pub frame_count: u64,
}

impl RecordingState {
    pub fn new() -> Self {
        Self {
            recording: false,
            started_at: None,
            elapsed_secs: 0,
            current_file_size_bytes: 0,
            current_bitrate_bps: MIN_BITRATE_BPS,
            stop_reason: None,
            frame_count: 0,
        }
    }

    /// Start a new recording session.
    pub fn start(&mut self, now: Instant) {
        self.recording = true;
        self.started_at = Some(now);
        self.elapsed_secs = 0;
        self.current_file_size_bytes = 0;
        self.current_bitrate_bps = MIN_BITRATE_BPS;
        self.stop_reason = None;
        self.frame_count = 0;
    }

    /// Stop recording with the given reason.
    pub fn stop(&mut self, reason: StopReason) {
        self.recording = false;
        self.stop_reason = Some(reason);
    }

    /// Update recording state with a new frame. Adjusts bitrate adaptively.
    /// Returns Some(StopReason) if recording must stop, None otherwise.
    pub fn on_frame(&mut self, now: Instant, complexity_score: f64) -> Option<StopReason> {
        if !self.recording {
            return None;
        }

        let start = self.started_at.unwrap();
        self.elapsed_secs = now.duration_since(start).as_secs();
        self.frame_count += 1;

        // Adapt bitrate to scene complexity.
        self.current_bitrate_bps = adaptive_bitrate(complexity_score);

        // Estimate file size from elapsed time and current bitrate.
        self.current_file_size_bytes = estimated_file_size(self.elapsed_secs, self.current_bitrate_bps);

        check_recording_limits(self.elapsed_secs, self.current_file_size_bytes)
    }

    /// Whether the recording indicator dot should be visible (pulsing at 1 Hz).
    /// Returns true when recording is active.
    pub fn indicator_visible(&self) -> bool {
        self.recording
    }

    /// Pulse opacity for the recording indicator (0.0–1.0).
    /// Sine wave at RECORDING_DOT_PULSE_HZ.
    pub fn indicator_pulse(&self, now: Instant) -> f64 {
        if !self.recording {
            return 0.0;
        }
        let start = self.started_at.unwrap();
        let t = now.duration_since(start).as_secs_f64();
        // Sine wave: full brightness at t=0, dim at t=0.5s, full at t=1.0s
        let phase = t * RECORDING_DOT_PULSE_HZ * 2.0 * std::f64::consts::PI;
        0.5 + 0.5 * phase.sin()
    }

    /// Formatted elapsed time as MM:SS or HH:MM:SS.
    pub fn elapsed_display(&self) -> String {
        let total = self.elapsed_secs;
        let h = total / 3600;
        let m = (total % 3600) / 60;
        let s = total % 60;
        if h > 0 {
            format!("{:02}:{:02}:{:02}", h, m, s)
        } else {
            format!("{:02}:{:02}", m, s)
        }
    }

    /// Whether the shutter button should show the stop icon (square) instead
    /// of the capture icon (circle).
    pub fn show_stop_button(&self) -> bool {
        self.recording
    }
}

impl Default for RecordingState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod bl2870_tests {
    use super::*;

    // -- Constants ----------------------------------------------------------

    #[test]
    fn bl2870_recording_dot_size_is_12px() {
        assert_eq!(RECORDING_DOT_SIZE_PX, 12, "BL2870: recording dot must be 12 px");
    }

    #[test]
    fn bl2870_recording_dot_pulses_at_1hz() {
        assert!((RECORDING_DOT_PULSE_HZ - 1.0).abs() < f64::EPSILON,
            "BL2870: pulse frequency must be 1 Hz");
    }

    #[test]
    fn bl2870_max_duration_is_30_minutes() {
        assert_eq!(MAX_RECORDING_DURATION_SECS, 30 * 60,
            "BL2870: max duration must be 30 minutes");
    }

    #[test]
    fn bl2870_max_file_size_is_4gb() {
        assert_eq!(MAX_RECORDING_FILE_SIZE_BYTES, 4 * 1024 * 1024 * 1024,
            "BL2870: max file size must be 4 GB");
    }

    #[test]
    fn bl2870_bitrate_range_8_to_20_mbps() {
        assert_eq!(MIN_BITRATE_BPS, 8_000_000, "BL2870: min bitrate must be 8 Mbps");
        assert_eq!(MAX_BITRATE_BPS, 20_000_000, "BL2870: max bitrate must be 20 Mbps");
    }

    #[test]
    fn bl2870_codec_h264_baseline() {
        assert_eq!(VIDEO_CODEC, "h264_baseline",
            "BL2870: video codec must be H.264 baseline profile");
    }

    #[test]
    fn bl2870_audio_aac() {
        assert_eq!(AUDIO_CODEC, "aac", "BL2870: audio codec must be AAC");
    }

    #[test]
    fn bl2870_container_mp4() {
        assert_eq!(CONTAINER_FORMAT, "mp4", "BL2870: container must be MP4");
    }

    // -- Filename generation ------------------------------------------------

    #[test]
    fn bl2870_video_filename_format() {
        let name = video_filename(2026, 11, 30, 14, 25, 7);
        assert_eq!(name, "VID_20261130_142507.mp4",
            "BL2870: filename must follow VID_YYYYMMDD_HHMMSS.mp4 format");
    }

    #[test]
    fn bl2870_video_filename_zero_padding() {
        let name = video_filename(2026, 1, 5, 3, 9, 2);
        assert_eq!(name, "VID_20260105_030902.mp4",
            "BL2870: all fields must be zero-padded");
    }

    // -- Adaptive bitrate ---------------------------------------------------

    #[test]
    fn bl2870_scene_complexity_low_maps_to_min_bitrate() {
        assert_eq!(SceneComplexity::Low.target_bitrate_bps(), MIN_BITRATE_BPS);
    }

    #[test]
    fn bl2870_scene_complexity_high_maps_to_max_bitrate() {
        assert_eq!(SceneComplexity::High.target_bitrate_bps(), MAX_BITRATE_BPS);
    }

    #[test]
    fn bl2870_scene_complexity_medium_is_midpoint() {
        let mid = SceneComplexity::Medium.target_bitrate_bps();
        let expected = (MIN_BITRATE_BPS + MAX_BITRATE_BPS) / 2;
        assert_eq!(mid, expected, "BL2870: medium complexity must map to midpoint bitrate");
    }

    #[test]
    fn bl2870_adaptive_bitrate_zero_returns_min() {
        assert_eq!(adaptive_bitrate(0.0), MIN_BITRATE_BPS);
    }

    #[test]
    fn bl2870_adaptive_bitrate_one_returns_max() {
        assert_eq!(adaptive_bitrate(1.0), MAX_BITRATE_BPS);
    }

    #[test]
    fn bl2870_adaptive_bitrate_half_returns_midpoint() {
        let mid = adaptive_bitrate(0.5);
        let expected = (MIN_BITRATE_BPS + MAX_BITRATE_BPS) / 2;
        assert_eq!(mid, expected, "BL2870: 0.5 complexity must yield midpoint bitrate");
    }

    #[test]
    fn bl2870_adaptive_bitrate_clamps_below_zero() {
        assert_eq!(adaptive_bitrate(-1.0), MIN_BITRATE_BPS,
            "BL2870: negative complexity must clamp to min bitrate");
    }

    #[test]
    fn bl2870_adaptive_bitrate_clamps_above_one() {
        assert_eq!(adaptive_bitrate(2.0), MAX_BITRATE_BPS,
            "BL2870: complexity > 1.0 must clamp to max bitrate");
    }

    // -- File size estimation -----------------------------------------------

    #[test]
    fn bl2870_estimated_file_size_calculation() {
        // 60 seconds at 8 Mbps = 480 Mbits = 60 MB
        let size = estimated_file_size(60, MIN_BITRATE_BPS);
        assert_eq!(size, 60 * 1_000_000, "BL2870: 60s at 8 Mbps must be 60 MB");
    }

    #[test]
    fn bl2870_estimated_file_size_at_max_bitrate() {
        // 60 seconds at 20 Mbps = 1200 Mbits = 150 MB
        let size = estimated_file_size(60, MAX_BITRATE_BPS);
        assert_eq!(size, 60 * 2_500_000, "BL2870: 60s at 20 Mbps must be 150 MB");
    }

    // -- Recording limits ---------------------------------------------------

    #[test]
    fn bl2870_no_limit_hit_within_bounds() {
        assert!(check_recording_limits(60, 100_000_000).is_none(),
            "BL2870: 60s and 100 MB must not trigger any limit");
    }

    #[test]
    fn bl2870_max_duration_triggers_stop() {
        let reason = check_recording_limits(MAX_RECORDING_DURATION_SECS, 0);
        assert_eq!(reason, Some(StopReason::MaxDuration),
            "BL2870: hitting 30 min must trigger MaxDuration");
    }

    #[test]
    fn bl2870_max_file_size_triggers_stop() {
        let reason = check_recording_limits(0, MAX_RECORDING_FILE_SIZE_BYTES);
        assert_eq!(reason, Some(StopReason::MaxFileSize),
            "BL2870: hitting 4 GB must trigger MaxFileSize");
    }

    #[test]
    fn bl2870_duration_limit_takes_priority_over_size() {
        let reason = check_recording_limits(
            MAX_RECORDING_DURATION_SECS,
            MAX_RECORDING_FILE_SIZE_BYTES,
        );
        assert_eq!(reason, Some(StopReason::MaxDuration),
            "BL2870: when both limits hit simultaneously, duration takes priority");
    }

    // -- Recording state machine --------------------------------------------

    #[test]
    fn bl2870_initial_state_not_recording() {
        let s = RecordingState::new();
        assert!(!s.recording);
        assert!(s.started_at.is_none());
        assert_eq!(s.elapsed_secs, 0);
        assert_eq!(s.frame_count, 0);
        assert!(s.stop_reason.is_none());
    }

    #[test]
    fn bl2870_start_begins_recording() {
        let mut s = RecordingState::new();
        let now = Instant::now();
        s.start(now);
        assert!(s.recording, "BL2870: must be recording after start");
        assert_eq!(s.started_at, Some(now));
        assert_eq!(s.elapsed_secs, 0);
        assert_eq!(s.frame_count, 0);
    }

    #[test]
    fn bl2870_stop_ends_recording_with_reason() {
        let mut s = RecordingState::new();
        s.start(Instant::now());
        s.stop(StopReason::UserStopped);
        assert!(!s.recording, "BL2870: must not be recording after stop");
        assert_eq!(s.stop_reason, Some(StopReason::UserStopped));
    }

    #[test]
    fn bl2870_on_frame_increments_frame_count() {
        let mut s = RecordingState::new();
        let now = Instant::now();
        s.start(now);
        s.on_frame(now, 0.5);
        assert_eq!(s.frame_count, 1, "BL2870: frame count must increment");
        s.on_frame(now, 0.5);
        assert_eq!(s.frame_count, 2);
    }

    #[test]
    fn bl2870_on_frame_when_not_recording_is_noop() {
        let mut s = RecordingState::new();
        let result = s.on_frame(Instant::now(), 0.5);
        assert!(result.is_none(), "BL2870: on_frame when idle must return None");
        assert_eq!(s.frame_count, 0);
    }

    #[test]
    fn bl2870_on_frame_adapts_bitrate() {
        let mut s = RecordingState::new();
        let now = Instant::now();
        s.start(now);

        s.on_frame(now, 0.0);
        assert_eq!(s.current_bitrate_bps, MIN_BITRATE_BPS);

        s.on_frame(now, 1.0);
        assert_eq!(s.current_bitrate_bps, MAX_BITRATE_BPS);
    }

    #[test]
    fn bl2870_indicator_visible_only_when_recording() {
        let mut s = RecordingState::new();
        assert!(!s.indicator_visible(), "BL2870: indicator hidden when idle");
        s.start(Instant::now());
        assert!(s.indicator_visible(), "BL2870: indicator visible when recording");
        s.stop(StopReason::UserStopped);
        assert!(!s.indicator_visible(), "BL2870: indicator hidden after stop");
    }

    #[test]
    fn bl2870_indicator_pulse_range() {
        let mut s = RecordingState::new();
        let start = Instant::now();
        s.start(start);

        // Sample pulse at several points; must always be in [0.0, 1.0].
        for ms in [0, 250, 500, 750, 1000, 1500, 2000] {
            let t = start + Duration::from_millis(ms);
            let p = s.indicator_pulse(t);
            assert!(p >= 0.0 && p <= 1.0,
                "BL2870: pulse at {}ms must be in [0,1], got {}", ms, p);
        }
    }

    #[test]
    fn bl2870_indicator_pulse_zero_when_not_recording() {
        let s = RecordingState::new();
        assert_eq!(s.indicator_pulse(Instant::now()), 0.0,
            "BL2870: pulse must be 0.0 when not recording");
    }

    #[test]
    fn bl2870_show_stop_button_during_recording() {
        let mut s = RecordingState::new();
        assert!(!s.show_stop_button(), "BL2870: no stop button when idle");
        s.start(Instant::now());
        assert!(s.show_stop_button(), "BL2870: stop button shown during recording");
        s.stop(StopReason::UserStopped);
        assert!(!s.show_stop_button(), "BL2870: no stop button after stop");
    }

    #[test]
    fn bl2870_elapsed_display_under_one_hour() {
        let mut s = RecordingState::new();
        s.start(Instant::now());
        s.elapsed_secs = 65; // 1:05
        assert_eq!(s.elapsed_display(), "01:05",
            "BL2870: under 1 hour must show MM:SS");
    }

    #[test]
    fn bl2870_elapsed_display_over_one_hour() {
        let mut s = RecordingState::new();
        s.start(Instant::now());
        s.elapsed_secs = 3661; // 1:01:01
        assert_eq!(s.elapsed_display(), "01:01:01",
            "BL2870: over 1 hour must show HH:MM:SS");
    }

    #[test]
    fn bl2870_elapsed_display_zero() {
        let s = RecordingState::new();
        assert_eq!(s.elapsed_display(), "00:00",
            "BL2870: zero elapsed must show 00:00");
    }

    // -- 60-second recording simulation -------------------------------------

    #[test]
    fn bl2870_sixty_second_recording_duration_and_size_in_range() {
        let mut s = RecordingState::new();
        let epoch = Instant::now();
        s.start(epoch);

        // Simulate 60 seconds of recording at ~30 fps with varying complexity.
        let frames = 60 * 30; // 1800 frames
        for i in 0..frames {
            let t = epoch + Duration::from_secs_f64(i as f64 / 30.0);
            // Vary complexity: low for first 20s, medium for next 20s, high for last 20s.
            let complexity = if i < 600 {
                0.1
            } else if i < 1200 {
                0.5
            } else {
                0.9
            };
            let stop = s.on_frame(t, complexity);
            assert!(stop.is_none(), "BL2870: 60s recording must not hit any limit");
        }

        // Verify duration is approximately 60 seconds.
        assert!(
            (s.elapsed_secs as i64 - 60).unsigned_abs() <= 1,
            "BL2870: 60s clip duration must be ±1s, got {}s",
            s.elapsed_secs
        );

        // Verify file size is within the adaptive range for 60 seconds.
        // At mixed complexity (avg ~0.5), expect ~midpoint bitrate.
        let min_expected = estimated_file_size(59, MIN_BITRATE_BPS);
        let max_expected = estimated_file_size(61, MAX_BITRATE_BPS);
        assert!(
            s.current_file_size_bytes >= min_expected && s.current_file_size_bytes <= max_expected,
            "BL2870: 60s file size {} must be within adaptive range [{}, {}]",
            s.current_file_size_bytes,
            min_expected,
            max_expected
        );

        assert_eq!(s.frame_count, frames as u64,
            "BL2870: must have captured all {} frames", frames);
    }

    #[test]
    fn bl2870_recording_stops_at_max_duration() {
        let mut s = RecordingState::new();
        let epoch = Instant::now();
        s.start(epoch);

        // Jump to just past 30 minutes.
        let late = epoch + Duration::from_secs(MAX_RECORDING_DURATION_SECS + 1);
        let stop = s.on_frame(late, 0.5);
        assert_eq!(stop, Some(StopReason::MaxDuration),
            "BL2870: must stop at max duration");
    }

    #[test]
    fn bl2870_recording_stops_at_max_file_size() {
        let mut s = RecordingState::new();
        let epoch = Instant::now();
        s.start(epoch);

        // Force file size past the limit by setting a very high bitrate scenario.
        // At max bitrate (20 Mbps), 4 GB is reached in ~1638 seconds (~27 min).
        let secs_to_4gb = MAX_RECORDING_FILE_SIZE_BYTES * 8 / MAX_BITRATE_BPS;
        let late = epoch + Duration::from_secs(secs_to_4gb + 1);
        let stop = s.on_frame(late, 1.0); // max complexity → max bitrate
        assert_eq!(stop, Some(StopReason::MaxFileSize),
            "BL2870: must stop at max file size");
    }
}

#[cfg(test)]
mod bl2868_tests {
    use super::*;

    // -- Timing constants ---------------------------------------------------

    #[test]
    fn bl2868_preview_start_budget_is_500ms() {
        assert_eq!(
            PREVIEW_START_BUDGET_MS, 500,
            "BL2868: preview start budget must be 500 ms"
        );
    }

    #[test]
    fn bl2868_target_fps_normal_is_30() {
        assert_eq!(
            TARGET_FPS_NORMAL, 30,
            "BL2868: normal target framerate must be 30 fps"
        );
    }

    #[test]
    fn bl2868_min_fps_under_load_is_15() {
        assert_eq!(
            MIN_FPS_UNDER_LOAD, 15,
            "BL2868: minimum framerate under load must be 15 fps"
        );
    }

    // -- Resolution ---------------------------------------------------------

    #[test]
    fn bl2868_standard_resolutions_include_1080p_and_720p() {
        assert!(
            STANDARD_RESOLUTIONS.contains(&Resolution::new(1920, 1080)),
            "BL2868: standard resolutions must include 1080p"
        );
        assert!(
            STANDARD_RESOLUTIONS.contains(&Resolution::new(1280, 720)),
            "BL2868: standard resolutions must include 720p"
        );
    }

    #[test]
    fn bl2868_available_resolutions_starts_with_native() {
        let native = Resolution::new(3840, 2160);
        let list = available_resolutions(native);
        assert_eq!(list[0], native, "BL2868: native must be first");
        assert!(
            list.len() >= 3,
            "BL2868: must offer native + at least 1080p + 720p"
        );
    }

    #[test]
    fn bl2868_available_resolutions_deduplicates_native() {
        // If native is 1920×1080, it should appear only once.
        let native = Resolution::new(1920, 1080);
        let list = available_resolutions(native);
        let count_1080 = list.iter().filter(|r| **r == Resolution::new(1920, 1080)).count();
        assert_eq!(
            count_1080, 1,
            "BL2868: native 1080p must not be duplicated"
        );
    }

    #[test]
    fn bl2868_resolution_label_format() {
        let r = Resolution::new(1920, 1080);
        assert_eq!(r.label(), "1920×1080", "BL2868: label uses × separator");
    }

    #[test]
    fn bl2868_resolution_aspect_ratio() {
        let r = Resolution::new(1920, 1080);
        let ar = r.aspect_ratio();
        assert!(
            (ar - 16.0 / 9.0).abs() < 0.01,
            "BL2868: 1920×1080 aspect ratio must be ~16:9, got {}",
            ar
        );
    }

    // -- Letterbox ----------------------------------------------------------

    #[test]
    fn bl2868_letterbox_matching_aspect_no_bars() {
        let cam = Resolution::new(1920, 1080);
        let layout = compute_letterbox(cam, 1920, 1080);
        assert_eq!(layout.frame_width, 1920);
        assert_eq!(layout.frame_height, 1080);
        assert!(!layout.has_horizontal_bars, "BL2868: no bars when aspect matches");
        assert!(!layout.has_vertical_bars, "BL2868: no bars when aspect matches");
    }

    #[test]
    fn bl2868_letterbox_wider_window_has_vertical_bars() {
        // 4:3 camera in 16:9 window → vertical bars on sides.
        let cam = Resolution::new(1024, 768);
        let layout = compute_letterbox(cam, 1920, 1080);
        assert!(
            layout.has_vertical_bars,
            "BL2868: wider window must produce vertical letterbox bars"
        );
        assert!(
            !layout.has_horizontal_bars,
            "BL2868: wider window must not produce horizontal bars"
        );
        assert!(
            layout.x_offset > 0,
            "BL2868: frame must be centred horizontally"
        );
    }

    #[test]
    fn bl2868_letterbox_taller_window_has_horizontal_bars() {
        // Window is taller than camera → horizontal bars top/bottom.
        let cam = Resolution::new(1920, 1080);
        let layout = compute_letterbox(cam, 1080, 1920);
        assert!(
            layout.has_horizontal_bars,
            "BL2868: taller window must produce horizontal letterbox bars"
        );
        assert!(
            !layout.has_vertical_bars,
            "BL2868: taller window must not produce vertical bars"
        );
        assert!(
            layout.y_offset > 0,
            "BL2868: frame must be centred vertically"
        );
    }

    #[test]
    fn bl2868_letterbox_preserves_aspect_ratio() {
        let cam = Resolution::new(1920, 1080);
        let layout = compute_letterbox(cam, 800, 600);
        let actual_ar = layout.frame_width as f64 / layout.frame_height as f64;
        let expected_ar = cam.aspect_ratio();
        assert!(
            (actual_ar - expected_ar).abs() < 0.02,
            "BL2868: letterbox must preserve camera aspect ratio (expected {}, got {})",
            expected_ar,
            actual_ar
        );
    }

    #[test]
    fn bl2868_letterbox_frame_fits_within_window() {
        let cam = Resolution::new(3840, 2160);
        let layout = compute_letterbox(cam, 1280, 720);
        assert!(
            layout.frame_width <= 1280,
            "BL2868: frame width must not exceed window width"
        );
        assert!(
            layout.frame_height <= 720,
            "BL2868: frame height must not exceed window height"
        );
    }

    // -- Framerate controller -----------------------------------------------

    #[test]
    fn bl2868_framerate_starts_at_normal() {
        let ctrl = FramerateController::new();
        assert_eq!(ctrl.target_fps(), 30, "BL2868: must start at 30 fps");
        assert!(!ctrl.is_throttled(), "BL2868: must not start throttled");
    }

    #[test]
    fn bl2868_framerate_throttles_after_slow_frames() {
        let mut ctrl = FramerateController::new();
        let mut now = Instant::now();

        // First frame establishes baseline.
        ctrl.record_frame(now);

        // Simulate SLOW_FRAME_THRESHOLD consecutive slow frames (>33ms each).
        for _ in 0..SLOW_FRAME_THRESHOLD {
            now += Duration::from_micros(FRAME_INTERVAL_NORMAL_US + 5000);
            ctrl.record_frame(now);
        }

        assert!(
            ctrl.is_throttled(),
            "BL2868: must throttle after {} slow frames",
            SLOW_FRAME_THRESHOLD
        );
        assert_eq!(
            ctrl.target_fps(),
            MIN_FPS_UNDER_LOAD,
            "BL2868: throttled target must be {} fps",
            MIN_FPS_UNDER_LOAD
        );
    }

    #[test]
    fn bl2868_framerate_recovers_after_good_frames() {
        let mut ctrl = FramerateController::new();
        let mut now = Instant::now();

        // Force into throttled mode.
        ctrl.record_frame(now);
        for _ in 0..SLOW_FRAME_THRESHOLD {
            now += Duration::from_micros(FRAME_INTERVAL_NORMAL_US + 5000);
            ctrl.record_frame(now);
        }
        assert!(ctrl.is_throttled());

        // Simulate RECOVERY_FRAME_THRESHOLD consecutive good frames (<33ms).
        for _ in 0..RECOVERY_FRAME_THRESHOLD {
            now += Duration::from_micros(FRAME_INTERVAL_NORMAL_US - 1000);
            ctrl.record_frame(now);
        }

        assert!(
            !ctrl.is_throttled(),
            "BL2868: must recover to normal after {} good frames",
            RECOVERY_FRAME_THRESHOLD
        );
        assert_eq!(
            ctrl.target_fps(),
            TARGET_FPS_NORMAL,
            "BL2868: recovered target must be {} fps",
            TARGET_FPS_NORMAL
        );
    }

    #[test]
    fn bl2868_framerate_never_drops_below_minimum() {
        let mut ctrl = FramerateController::new();
        let mut now = Instant::now();
        ctrl.record_frame(now);

        // Simulate extremely slow frames.
        for _ in 0..20 {
            now += Duration::from_millis(200);
            ctrl.record_frame(now);
        }

        assert!(
            ctrl.is_throttled(),
            "BL2868: extreme load must trigger throttle"
        );
        assert_eq!(
            ctrl.target_fps(),
            MIN_FPS_UNDER_LOAD,
            "BL2868: framerate must not drop below {} fps",
            MIN_FPS_UNDER_LOAD
        );
    }

    // -- Permission denied state --------------------------------------------

    #[test]
    fn bl2868_permission_denied_message_is_set() {
        assert!(
            !PERMISSION_DENIED_MESSAGE.is_empty(),
            "BL2868: permission denied message must not be empty"
        );
    }

    #[test]
    fn bl2868_permission_denied_action_label_matches_spec() {
        assert_eq!(
            PERMISSION_DENIED_ACTION_LABEL,
            "Grant camera access in Settings",
            "BL2868: action label must match spec exactly"
        );
    }

    #[test]
    fn bl2868_settings_privacy_uri_is_correct() {
        assert_eq!(
            SETTINGS_PRIVACY_URI,
            "sankasi-settings://privacy-security",
            "BL2868: Settings URI must point to privacy-security pane"
        );
    }

    #[test]
    fn bl2868_camera_permission_string() {
        assert_eq!(
            CAMERA_PERMISSION,
            "camera.read",
            "BL2868: permission capability must be camera.read"
        );
    }

    // -- Preview start budget -----------------------------------------------

    #[test]
    fn bl2868_preview_within_budget_passes_under_500ms() {
        let open = Instant::now();
        let first_frame = open + Duration::from_millis(300);
        assert!(
            preview_within_budget(open, first_frame),
            "BL2868: 300 ms must be within 500 ms budget"
        );
    }

    #[test]
    fn bl2868_preview_within_budget_fails_over_500ms() {
        let open = Instant::now();
        let first_frame = open + Duration::from_millis(600);
        assert!(
            !preview_within_budget(open, first_frame),
            "BL2868: 600 ms must exceed 500 ms budget"
        );
    }

    #[test]
    fn bl2868_preview_at_exact_budget_boundary_passes() {
        let open = Instant::now();
        let first_frame = open + Duration::from_millis(500);
        assert!(
            preview_within_budget(open, first_frame),
            "BL2868: exactly 500 ms must pass the budget check"
        );
    }
}

// ---------------------------------------------------------------------------
// BL2871: Camera self-timer
// ---------------------------------------------------------------------------

/// Countdown numeral size in pixels.
pub const TIMER_NUMERAL_SIZE_PX: u32 = 96;

/// Timer tick interval (1 Hz).
pub const TIMER_TICK_INTERVAL: Duration = Duration::from_secs(1);

/// Available self-timer durations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerOption {
    /// No timer — immediate capture.
    Off,
    /// 3-second countdown.
    ThreeSeconds,
    /// 10-second countdown.
    TenSeconds,
}

impl TimerOption {
    /// Duration in seconds, or 0 for Off.
    pub fn duration_secs(self) -> u32 {
        match self {
            TimerOption::Off => 0,
            TimerOption::ThreeSeconds => 3,
            TimerOption::TenSeconds => 10,
        }
    }

    /// Human-readable label for the toolbar menu.
    pub fn label(self) -> &'static str {
        match self {
            TimerOption::Off => "Off",
            TimerOption::ThreeSeconds => "3 s",
            TimerOption::TenSeconds => "10 s",
        }
    }

    /// Whether this option starts a countdown.
    pub fn is_active(self) -> bool {
        !matches!(self, TimerOption::Off)
    }
}

impl Default for TimerOption {
    fn default() -> Self {
        TimerOption::Off
    }
}

/// Camera capture mode — switching modes resets any active timer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureMode {
    Photo,
    Video,
}

impl Default for CaptureMode {
    fn default() -> Self {
        CaptureMode::Photo
    }
}

/// State of the self-timer countdown.
#[derive(Debug)]
pub struct TimerState {
    /// Selected timer option.
    option: TimerOption,
    /// Remaining seconds in the current countdown (0 when idle).
    remaining_secs: u32,
    /// Whether the countdown is actively ticking.
    counting_down: bool,
    /// Whether audible tick is enabled.
    audible_tick: bool,
    /// Current capture mode.
    mode: CaptureMode,
    /// Timestamp when the countdown started (for ring animation).
    started_at: Option<Instant>,
    /// Total countdown duration for the current run (for ring fraction).
    total_duration_secs: u32,
}

impl TimerState {
    pub fn new() -> Self {
        Self {
            option: TimerOption::default(),
            remaining_secs: 0,
            counting_down: false,
            audible_tick: true,
            mode: CaptureMode::default(),
            started_at: None,
            total_duration_secs: 0,
        }
    }

    /// Set the timer option. Does not start the countdown — call `start()` for that.
    pub fn set_option(&mut self, option: TimerOption) {
        self.option = option;
    }

    /// Current timer option.
    pub fn option(&self) -> TimerOption {
        self.option
    }

    /// Toggle audible tick on/off.
    pub fn set_audible_tick(&mut self, enabled: bool) {
        self.audible_tick = enabled;
    }

    /// Whether audible tick is enabled.
    pub fn audible_tick(&self) -> bool {
        self.audible_tick
    }

    /// Start the countdown if the selected option is active.
    /// Returns `true` if a countdown was started.
    pub fn start(&mut self, now: Instant) -> bool {
        if !self.option.is_active() {
            return false;
        }
        self.total_duration_secs = self.option.duration_secs();
        self.remaining_secs = self.total_duration_secs;
        self.counting_down = true;
        self.started_at = Some(now);
        true
    }

    /// Advance the timer by one tick (call at 1 Hz).
    /// Returns `TimerTickResult` indicating what happened.
    pub fn tick(&mut self, _now: Instant) -> TimerTickResult {
        if !self.counting_down {
            return TimerTickResult::Idle;
        }
        if self.remaining_secs == 0 {
            // Countdown finished — trigger capture.
            self.counting_down = false;
            self.started_at = None;
            return TimerTickResult::Capture;
        }
        self.remaining_secs -= 1;
        if self.remaining_secs == 0 {
            self.counting_down = false;
            self.started_at = None;
            TimerTickResult::Capture
        } else {
            TimerTickResult::Tick {
                remaining: self.remaining_secs,
                play_sound: self.audible_tick,
            }
        }
    }

    /// Cancel the timer (e.g. on mode switch or manual stop).
    /// Resets the countdown and ring indicator.
    pub fn cancel(&mut self) {
        self.counting_down = false;
        self.remaining_secs = 0;
        self.started_at = None;
        self.total_duration_secs = 0;
    }

    /// Switch capture mode. Cancels any active countdown per spec.
    pub fn switch_mode(&mut self, mode: CaptureMode) {
        if self.mode != mode {
            self.cancel();
            self.mode = mode;
        }
    }

    /// Current capture mode.
    pub fn mode(&self) -> CaptureMode {
        self.mode
    }

    /// Whether the timer is currently counting down.
    pub fn is_counting_down(&self) -> bool {
        self.counting_down
    }

    /// Remaining seconds in the countdown (0 when idle).
    pub fn remaining_secs(&self) -> u32 {
        self.remaining_secs
    }

    /// The numeral to display centred on screen during countdown.
    /// Returns `None` when not counting down.
    pub fn display_numeral(&self) -> Option<u32> {
        if self.counting_down && self.remaining_secs > 0 {
            Some(self.remaining_secs)
        } else {
            None
        }
    }

    /// Fraction of the ring remaining (1.0 = full, 0.0 = empty).
    /// Used to draw the shrinking indicator ring around the shutter button.
    /// Returns 0.0 when not counting down.
    pub fn ring_fraction(&self, now: Instant) -> f64 {
        if !self.counting_down || self.total_duration_secs == 0 {
            return 0.0;
        }
        let Some(started) = self.started_at else {
            return 0.0;
        };
        let elapsed = now.duration_since(started).as_secs_f64();
        let total = self.total_duration_secs as f64;
        let fraction = 1.0 - (elapsed / total);
        fraction.clamp(0.0, 1.0)
    }

    /// Called after a capture completes (photo taken or video stopped).
    /// Resets the timer so it does not auto-restart.
    pub fn on_capture_complete(&mut self) {
        self.cancel();
    }
}

impl Default for TimerState {
    fn default() -> Self {
        Self::new()
    }
}

/// Result of a single timer tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerTickResult {
    /// Timer is not active.
    Idle,
    /// Countdown decremented; UI should update numeral and optionally play sound.
    Tick { remaining: u32, play_sound: bool },
    /// Countdown reached zero; trigger capture now.
    Capture,
}

// ---------------------------------------------------------------------------
// BL2871 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2871_tests {
    use super::*;

    // -- TimerOption --------------------------------------------------------

    #[test]
    fn bl2871_timer_option_durations() {
        assert_eq!(TimerOption::Off.duration_secs(), 0);
        assert_eq!(TimerOption::ThreeSeconds.duration_secs(), 3);
        assert_eq!(TimerOption::TenSeconds.duration_secs(), 10);
    }

    #[test]
    fn bl2871_timer_option_labels() {
        assert_eq!(TimerOption::Off.label(), "Off");
        assert_eq!(TimerOption::ThreeSeconds.label(), "3 s");
        assert_eq!(TimerOption::TenSeconds.label(), "10 s");
    }

    #[test]
    fn bl2871_timer_option_is_active() {
        assert!(!TimerOption::Off.is_active());
        assert!(TimerOption::ThreeSeconds.is_active());
        assert!(TimerOption::TenSeconds.is_active());
    }

    #[test]
    fn bl2871_timer_option_default_is_off() {
        assert_eq!(TimerOption::default(), TimerOption::Off);
    }

    // -- TimerState lifecycle -----------------------------------------------

    #[test]
    fn bl2871_timer_starts_idle() {
        let t = TimerState::new();
        assert!(!t.is_counting_down());
        assert_eq!(t.remaining_secs(), 0);
        assert!(t.display_numeral().is_none());
    }

    #[test]
    fn bl2871_start_with_off_option_returns_false() {
        let mut t = TimerState::new();
        t.set_option(TimerOption::Off);
        assert!(!t.start(Instant::now()));
        assert!(!t.is_counting_down());
    }

    #[test]
    fn bl2871_start_10s_sets_remaining_to_10() {
        let mut t = TimerState::new();
        t.set_option(TimerOption::TenSeconds);
        assert!(t.start(Instant::now()));
        assert!(t.is_counting_down());
        assert_eq!(t.remaining_secs(), 10);
        assert_eq!(t.display_numeral(), Some(10));
    }

    #[test]
    fn bl2871_start_3s_sets_remaining_to_3() {
        let mut t = TimerState::new();
        t.set_option(TimerOption::ThreeSeconds);
        assert!(t.start(Instant::now()));
        assert_eq!(t.remaining_secs(), 3);
    }

    // -- Tick sequence (10→0 at 1 Hz) ---------------------------------------

    #[test]
    fn bl2871_ten_second_countdown_decrements_10_to_0() {
        let mut t = TimerState::new();
        t.set_option(TimerOption::TenSeconds);
        let start = Instant::now();
        t.start(start);

        // Tick 10 times: 10→9, 9→8, ..., 1→0(Capture).
        let mut numerals = Vec::new();
        for _ in 0..10 {
            let result = t.tick(start);
            match result {
                TimerTickResult::Tick { remaining, .. } => numerals.push(remaining),
                TimerTickResult::Capture => numerals.push(0),
                TimerTickResult::Idle => panic!("BL2871: unexpected Idle during countdown"),
            }
        }
        assert_eq!(
            numerals,
            vec![9, 8, 7, 6, 5, 4, 3, 2, 1, 0],
            "BL2871: 10 s timer must decrement 10→0 at 1 Hz intervals"
        );
    }

    #[test]
    fn bl2871_three_second_countdown_decrements_3_to_0() {
        let mut t = TimerState::new();
        t.set_option(TimerOption::ThreeSeconds);
        let start = Instant::now();
        t.start(start);

        let mut results = Vec::new();
        for _ in 0..3 {
            results.push(t.tick(start));
        }
        assert_eq!(results[0], TimerTickResult::Tick { remaining: 2, play_sound: true });
        assert_eq!(results[1], TimerTickResult::Tick { remaining: 1, play_sound: true });
        assert_eq!(results[2], TimerTickResult::Capture);
    }

    #[test]
    fn bl2871_tick_when_idle_returns_idle() {
        let mut t = TimerState::new();
        assert_eq!(t.tick(Instant::now()), TimerTickResult::Idle);
    }

    // -- Audible tick toggle ------------------------------------------------

    #[test]
    fn bl2871_audible_tick_default_is_on() {
        let t = TimerState::new();
        assert!(t.audible_tick());
    }

    #[test]
    fn bl2871_audible_tick_toggle_disables_sound() {
        let mut t = TimerState::new();
        t.set_audible_tick(false);
        t.set_option(TimerOption::ThreeSeconds);
        t.start(Instant::now());
        let result = t.tick(Instant::now());
        assert_eq!(
            result,
            TimerTickResult::Tick { remaining: 2, play_sound: false },
            "BL2871: audible tick must be disabled when toggled off"
        );
    }

    // -- Mode switch cancels timer ------------------------------------------

    #[test]
    fn bl2871_switch_mode_cancels_active_countdown() {
        let mut t = TimerState::new();
        t.set_option(TimerOption::TenSeconds);
        t.start(Instant::now());
        assert!(t.is_counting_down());

        t.switch_mode(CaptureMode::Video);
        assert!(
            !t.is_counting_down(),
            "BL2871: switching to video mid-countdown must cancel timer"
        );
        assert_eq!(t.remaining_secs(), 0);
        assert_eq!(t.mode(), CaptureMode::Video);
    }

    #[test]
    fn bl2871_switch_to_same_mode_does_not_cancel() {
        let mut t = TimerState::new();
        t.set_option(TimerOption::TenSeconds);
        t.start(Instant::now());
        t.switch_mode(CaptureMode::Photo); // same as default
        assert!(
            t.is_counting_down(),
            "BL2871: switching to same mode must not cancel timer"
        );
    }

    // -- Capture complete resets timer --------------------------------------

    #[test]
    fn bl2871_capture_complete_resets_timer() {
        let mut t = TimerState::new();
        t.set_option(TimerOption::ThreeSeconds);
        t.start(Instant::now());
        t.on_capture_complete();
        assert!(!t.is_counting_down());
        assert_eq!(t.remaining_secs(), 0);
    }

    // -- Ring fraction ------------------------------------------------------

    #[test]
    fn bl2871_ring_fraction_full_at_start() {
        let mut t = TimerState::new();
        t.set_option(TimerOption::TenSeconds);
        let now = Instant::now();
        t.start(now);
        let frac = t.ring_fraction(now);
        assert!(
            (frac - 1.0).abs() < 0.01,
            "BL2871: ring must be full (1.0) at countdown start, got {frac}"
        );
    }

    #[test]
    fn bl2871_ring_fraction_zero_when_idle() {
        let t = TimerState::new();
        assert_eq!(t.ring_fraction(Instant::now()), 0.0);
    }

    #[test]
    fn bl2871_ring_fraction_shrinks_linearly() {
        let mut t = TimerState::new();
        t.set_option(TimerOption::TenSeconds);
        let start = Instant::now();
        t.start(start);

        // At halfway (5 s elapsed of 10 s), fraction should be ~0.5.
        let halfway = start + Duration::from_secs(5);
        let frac = t.ring_fraction(halfway);
        assert!(
            (frac - 0.5).abs() < 0.05,
            "BL2871: ring fraction at halfway must be ~0.5, got {frac}"
        );
    }

    #[test]
    fn bl2871_ring_fraction_clamps_to_zero_after_expiry() {
        let mut t = TimerState::new();
        t.set_option(TimerOption::ThreeSeconds);
        let start = Instant::now();
        t.start(start);

        // Well past the countdown duration.
        let late = start + Duration::from_secs(100);
        let frac = t.ring_fraction(late);
        assert_eq!(frac, 0.0, "BL2871: ring fraction must clamp to 0.0 after expiry");
    }

    // -- Numeral display ----------------------------------------------------

    #[test]
    fn bl2871_display_numeral_none_when_idle() {
        let t = TimerState::new();
        assert!(t.display_numeral().is_none());
    }

    #[test]
    fn bl2871_display_numeral_shows_remaining_during_countdown() {
        let mut t = TimerState::new();
        t.set_option(TimerOption::TenSeconds);
        t.start(Instant::now());
        assert_eq!(t.display_numeral(), Some(10));
        t.tick(Instant::now());
        assert_eq!(t.display_numeral(), Some(9));
    }

    // -- Constants ----------------------------------------------------------

    #[test]
    fn bl2871_numeral_size_is_96px() {
        assert_eq!(TIMER_NUMERAL_SIZE_PX, 96, "BL2871: countdown numeral must be 96 px");
    }

    #[test]
    fn bl2871_tick_interval_is_one_second() {
        assert_eq!(TIMER_TICK_INTERVAL, Duration::from_secs(1));
    }
}

// ---------------------------------------------------------------------------
// BL3141: Video recording audio capture — AAC-LC 128 kbps stereo muxed into MP4
// ---------------------------------------------------------------------------

/// BL3141: Audio bitrate in bits per second (128 kbps).
pub const AUDIO_BITRATE_BPS: u64 = 128_000;

/// BL3141: Number of audio channels (stereo).
pub const AUDIO_CHANNELS: u32 = 2;

/// BL3141: Audio sample rate in Hz (standard for AAC-LC).
pub const AUDIO_SAMPLE_RATE_HZ: u32 = 48_000;

/// BL3141: Maximum allowed drift between audio and video track durations (ms).
pub const AUDIO_VIDEO_SYNC_TOLERANCE_MS: u64 = 50;

/// BL3141: Default PulseAudio source name for microphone capture.
pub const DEFAULT_PULSE_SOURCE: &str = "@DEFAULT_SOURCE@";

/// BL3141: Audio capture configuration for video recording.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioCaptureConfig {
    /// Whether audio capture is enabled (microphone permission granted).
    pub enabled: bool,
    /// Whether the audio stream is muted (toggle without stopping video).
    pub muted: bool,
    /// PulseAudio source name.
    pub source: String,
    /// Audio codec identifier.
    pub codec: String,
    /// Bitrate in bits per second.
    pub bitrate_bps: u64,
    /// Number of channels.
    pub channels: u32,
    /// Sample rate in Hz.
    pub sample_rate_hz: u32,
}

impl AudioCaptureConfig {
    /// Create a new audio capture config with default AAC-LC 128 kbps stereo settings.
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            muted: false,
            source: DEFAULT_PULSE_SOURCE.to_string(),
            codec: AUDIO_CODEC.to_string(),
            bitrate_bps: AUDIO_BITRATE_BPS,
            channels: AUDIO_CHANNELS,
            sample_rate_hz: AUDIO_SAMPLE_RATE_HZ,
        }
    }

    /// Toggle mute state. Muting disables the audio stream without stopping video.
    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
    }

    /// Whether audio data should actually be captured this frame.
    /// Returns false if disabled or muted.
    pub fn should_capture(&self) -> bool {
        self.enabled && !self.muted
    }

    /// Estimated audio bytes for a given duration in seconds.
    pub fn estimated_audio_bytes(&self, duration_secs: u64) -> u64 {
        if !self.should_capture() {
            return 0;
        }
        (self.bitrate_bps / 8) * duration_secs
    }
}

/// BL3141: Validate that audio and video track durations are within sync tolerance.
/// Returns true if the absolute difference is ≤ AUDIO_VIDEO_SYNC_TOLERANCE_MS.
pub fn audio_video_in_sync(audio_ms: u64, video_ms: u64) -> bool {
    audio_ms.abs_diff(video_ms) <= AUDIO_VIDEO_SYNC_TOLERANCE_MS
}

/// BL3141: Check whether an audio waveform buffer contains non-silent samples.
/// A buffer is considered non-silent if any sample exceeds the silence threshold.
pub fn waveform_is_non_silent(samples: &[i16], silence_threshold: i16) -> bool {
    samples.iter().any(|&s| s.abs() > silence_threshold)
}

#[cfg(test)]
mod bl3141_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3141_audio_codec_is_aac_lc() {
        assert_eq!(AUDIO_CODEC, "aac", "BL3141: audio codec must be aac (AAC-LC profile)");
    }

    #[test]
    fn bl3141_audio_bitrate_is_128kbps() {
        assert_eq!(AUDIO_BITRATE_BPS, 128_000, "BL3141: bitrate must be 128 kbps");
    }

    #[test]
    fn bl3141_audio_channels_is_stereo() {
        assert_eq!(AUDIO_CHANNELS, 2, "BL3141: must be stereo");
    }

    #[test]
    fn bl3141_audio_sample_rate_is_48khz() {
        assert_eq!(AUDIO_SAMPLE_RATE_HZ, 48_000);
    }

    #[test]
    fn bl3141_sync_tolerance_is_50ms() {
        assert_eq!(AUDIO_VIDEO_SYNC_TOLERANCE_MS, 50, "BL3141: sync tolerance must be ±50 ms");
    }

    // -- AudioCaptureConfig -----------------------------------------------

    #[test]
    fn bl3141_config_enabled_has_correct_defaults() {
        let cfg = AudioCaptureConfig::new(true);
        assert!(cfg.enabled);
        assert!(!cfg.muted);
        assert_eq!(cfg.codec, "aac", "BL3141: codec must match AUDIO_CODEC constant");
        assert_eq!(cfg.bitrate_bps, 128_000);
        assert_eq!(cfg.channels, 2);
        assert_eq!(cfg.sample_rate_hz, 48_000);
        assert_eq!(cfg.source, DEFAULT_PULSE_SOURCE);
    }

    #[test]
    fn bl3141_config_disabled_should_not_capture() {
        let cfg = AudioCaptureConfig::new(false);
        assert!(!cfg.should_capture(), "BL3141: disabled config must not capture");
    }

    #[test]
    fn bl3141_toggle_mute_flips_state() {
        let mut cfg = AudioCaptureConfig::new(true);
        assert!(!cfg.muted);
        cfg.toggle_mute();
        assert!(cfg.muted, "BL3141: toggle_mute must set muted=true");
        assert!(!cfg.should_capture(), "BL3141: muted config must not capture");
        cfg.toggle_mute();
        assert!(!cfg.muted, "BL3141: second toggle must restore unmuted");
        assert!(cfg.should_capture());
    }

    #[test]
    fn bl3141_mute_does_not_disable() {
        let mut cfg = AudioCaptureConfig::new(true);
        cfg.toggle_mute();
        assert!(cfg.enabled, "BL3141: mute must NOT change enabled flag");
    }

    #[test]
    fn bl3141_estimated_audio_bytes_for_5_seconds() {
        let cfg = AudioCaptureConfig::new(true);
        // 128 kbps / 8 = 16 kB/s × 5 s = 80 kB
        assert_eq!(cfg.estimated_audio_bytes(5), 80_000);
    }

    #[test]
    fn bl3141_estimated_audio_bytes_zero_when_muted() {
        let mut cfg = AudioCaptureConfig::new(true);
        cfg.toggle_mute();
        assert_eq!(cfg.estimated_audio_bytes(5), 0, "BL3141: muted must produce zero bytes");
    }

    #[test]
    fn bl3141_estimated_audio_bytes_zero_when_disabled() {
        let cfg = AudioCaptureConfig::new(false);
        assert_eq!(cfg.estimated_audio_bytes(10), 0);
    }

    // -- Audio-video sync -------------------------------------------------

    #[test]
    fn bl3141_exact_match_is_in_sync() {
        assert!(audio_video_in_sync(5000, 5000));
    }

    #[test]
    fn bl3141_within_tolerance_is_in_sync() {
        assert!(audio_video_in_sync(5000, 5049), "BL3141: 49 ms drift must be in sync");
        assert!(audio_video_in_sync(5050, 5000), "BL3141: -50 ms drift must be in sync");
    }

    #[test]
    fn bl3141_at_tolerance_boundary_is_in_sync() {
        assert!(audio_video_in_sync(5000, 5050), "BL3141: exactly 50 ms must be in sync");
    }

    #[test]
    fn bl3141_beyond_tolerance_is_out_of_sync() {
        assert!(!audio_video_in_sync(5000, 5051), "BL3141: 51 ms drift must fail sync");
        assert!(!audio_video_in_sync(5000, 4949), "BL3141: -51 ms drift must fail sync");
    }

    // -- Waveform silence detection ---------------------------------------

    #[test]
    fn bl3141_silent_buffer_detected() {
        let samples = vec![0i16; 1000];
        assert!(!waveform_is_non_silent(&samples, 100), "BL3141: all-zero buffer must be silent");
    }

    #[test]
    fn bl3141_non_silent_buffer_detected() {
        let mut samples = vec![0i16; 1000];
        samples[500] = 1000;
        assert!(waveform_is_non_silent(&samples, 100), "BL3141: buffer with loud sample must be non-silent");
    }

    #[test]
    fn bl3141_below_threshold_is_silent() {
        let samples = vec![50i16; 1000];
        assert!(!waveform_is_non_silent(&samples, 100), "BL3141: samples below threshold must be silent");
    }

    #[test]
    fn bl3141_empty_buffer_is_silent() {
        assert!(!waveform_is_non_silent(&[], 100), "BL3141: empty buffer must be silent");
    }
}


// ---------------------------------------------------------------------------
// BL3143: Self-timer circular progress arc — visual-only feedback
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3143_tests {
    use super::*;

    // -- TimerState ring_fraction linearity ----------------------------------

    #[test]
    fn bl3143_ring_fraction_starts_at_one() {
        let mut ts = TimerState::new();
        ts.set_option(TimerOption::TenSeconds);
        let start = Instant::now();
        ts.start(start);
        // At t=0, fraction should be ~1.0 (full arc).
        let frac = ts.ring_fraction(start);
        assert!((frac - 1.0).abs() < 0.01,
            "BL3143: ring fraction at start must be ~1.0, got {}", frac);
    }

    #[test]
    fn bl3143_ring_fraction_ends_at_zero() {
        let mut ts = TimerState::new();
        ts.set_option(TimerOption::ThreeSeconds);
        let start = Instant::now();
        ts.start(start);
        // Simulate elapsed time >= total duration.
        let end = start + Duration::from_secs(3);
        let frac = ts.ring_fraction(end);
        assert!(frac <= 0.01,
            "BL3143: ring fraction at end must be ~0.0, got {}", frac);
    }

    #[test]
    fn bl3143_ring_fraction_linear_at_midpoint() {
        let mut ts = TimerState::new();
        ts.set_option(TimerOption::TenSeconds);
        let start = Instant::now();
        ts.start(start);
        // At t=5s (halfway through 10s), fraction should be ~0.5.
        let mid = start + Duration::from_secs(5);
        let frac = ts.ring_fraction(mid);
        assert!((frac - 0.5).abs() < 0.05,
            "BL3143: ring fraction at midpoint must be ~0.5 (linear), got {}", frac);
    }

    #[test]
    fn bl3143_ring_fraction_is_zero_when_idle() {
        let ts = TimerState::new();
        let frac = ts.ring_fraction(Instant::now());
        assert_eq!(frac, 0.0,
            "BL3143: ring fraction must be 0 when timer is idle");
    }

    // -- No tick sound design decision -------------------------------------

    #[test]
    fn bl3143_default_audible_tick_can_be_disabled() {
        let mut ts = TimerState::new();
        ts.set_audible_tick(false);
        assert!(!ts.audible_tick(),
            "BL3143: audible tick must be disableable for silent visual-only feedback");
    }

    #[test]
    fn bl3143_tick_result_respects_silent_mode() {
        let mut ts = TimerState::new();
        ts.set_option(TimerOption::TenSeconds);
        ts.set_audible_tick(false);
        let start = Instant::now();
        ts.start(start);
        // Tick once.
        let result = ts.tick(start + Duration::from_secs(1));
        match result {
            TimerTickResult::Tick { play_sound, .. } => {
                assert!(!play_sound,
                    "BL3143: tick must not request sound when audible_tick is false");
            }
            _ => panic!("BL3143: expected Tick result"),
        }
    }

    // -- Capture fires at correct time -------------------------------------

    #[test]
    fn bl3143_capture_fires_after_10s_countdown() {
        let mut ts = TimerState::new();
        ts.set_option(TimerOption::TenSeconds);
        let start = Instant::now();
        ts.start(start);

        // Tick 10 times (simulating 1 Hz ticks).
        let mut captured = false;
        for i in 1..=10 {
            let result = ts.tick(start + Duration::from_secs(i));
            if result == TimerTickResult::Capture {
                captured = true;
                // Verify capture happens at exactly the 10th tick.
                assert_eq!(i, 10,
                    "BL3143: capture must fire at tick 10 for 10s timer, fired at {}", i);
                break;
            }
        }
        assert!(captured, "BL3143: capture must fire after 10s countdown completes");
    }

    #[test]
    fn bl3143_capture_fires_after_3s_countdown() {
        let mut ts = TimerState::new();
        ts.set_option(TimerOption::ThreeSeconds);
        let start = Instant::now();
        ts.start(start);

        let mut captured = false;
        for i in 1..=3 {
            let result = ts.tick(start + Duration::from_secs(i));
            if result == TimerTickResult::Capture {
                captured = true;
                assert_eq!(i, 3,
                    "BL3143: capture must fire at tick 3 for 3s timer, fired at {}", i);
                break;
            }
        }
        assert!(captured, "BL3143: capture must fire after 3s countdown completes");
    }

    // -- Ring fraction precision (±0.1s tolerance) -------------------------

    #[test]
    fn bl3143_ring_fraction_precision_within_tolerance() {
        let mut ts = TimerState::new();
        ts.set_option(TimerOption::TenSeconds);
        let start = Instant::now();
        ts.start(start);

        // Check fraction at several points; each should be within ±0.01 (0.1s / 10s).
        for secs in [1, 2, 3, 4, 5, 6, 7, 8, 9] {
            let t = start + Duration::from_secs(secs);
            let frac = ts.ring_fraction(t);
            let expected = 1.0 - (secs as f64 / 10.0);
            assert!((frac - expected).abs() < 0.01,
                "BL3143: at {}s, fraction={} expected={} (tolerance ±0.01)",
                secs, frac, expected);
        }
    }

    // -- Arc rendering integration -----------------------------------------

    #[test]
    fn bl3143_progress_arc_renders_with_accent_colour() {
        use sankasi_toolkit::render::{Renderer, u32_to_rgb};

        let mut buf = Renderer::new(100, 100);
        let accent = [0x64u8, 0xB5, 0xF6];
        sankasi_toolkit::controls::draw_progress_arc(
            &mut buf, 50.0, 50.0, 30.0, 0.75, 3.0, accent,
        );

        // Verify that some pixels near the arc are the accent colour.
        // At 75% sweep, the arc covers 270 degrees from top clockwise.
        // Check pixels near 3 o'clock (right edge of circle).
        let w = buf.size().0;
        let h = buf.size().1;
        let pixels = buf.pixels();
        let mut found_accent = false;
        for dy in 0i32..=6 {
            for dx in 0i32..=6 {
                let px = (80 + dx) as u32;
                let py = (48 + dy) as u32;
                if px < w && py < h {
                    let rgb = u32_to_rgb(pixels[(py * w + px) as usize]);
                    if rgb[0] == accent[0] && rgb[1] == accent[1] && rgb[2] == accent[2] {
                        found_accent = true;
                        break;
                    }
                }
            }
            if found_accent { break; }
        }
        assert!(found_accent,
            "BL3143: progress arc must render accent-coloured pixels");
    }

    #[test]
    fn bl3143_progress_arc_empty_fraction_draws_nothing() {
        use sankasi_toolkit::render::{Renderer, u32_to_rgb};

        let mut buf = Renderer::new(100, 100);
        // Fill with known background.
        buf.clear([0, 0, 0]);
        sankasi_toolkit::controls::draw_progress_arc(
            &mut buf, 50.0, 50.0, 30.0, 0.0, 3.0, [255, 0, 0],
        );

        // No red pixels should exist (arc is empty).
        let w = buf.size().0;
        let h = buf.size().1;
        let pixels = buf.pixels();
        let mut found_red = false;
        for y in 0..h {
            for x in 0..w {
                let rgb = u32_to_rgb(pixels[(y * w + x) as usize]);
                if rgb[0] == 255 && rgb[1] == 0 && rgb[2] == 0 {
                    found_red = true;
                    break;
                }
            }
            if found_red { break; }
        }
        assert!(!found_red,
            "BL3143: zero-fraction arc must not draw any pixels");
    }

    #[test]
    fn bl3143_progress_arc_full_circle() {
        use sankasi_toolkit::render::{Renderer, u32_to_rgb};

        let mut buf = Renderer::new(100, 100);
        let accent = [0x64u8, 0xB5, 0xF6];
        sankasi_toolkit::controls::draw_progress_arc(
            &mut buf, 50.0, 50.0, 30.0, 1.0, 3.0, accent,
        );

        // Full circle: check pixels at top, right, bottom, left of the arc.
        let w = buf.size().0;
        let h = buf.size().1;
        let pixels = buf.pixels();
        let positions: [(u32, u32); 4] = [
            (50, 20),  // top
            (80, 50),  // right
            (50, 80),  // bottom
            (20, 50),  // left
        ];
        for &(tx, ty) in &positions {
            let mut found = false;
            for dy in 0i32..=6 {
                for dx in 0i32..=6 {
                    let px_i = tx as i32 - 3 + dx;
                    let py_i = ty as i32 - 3 + dy;
                    if px_i >= 0 && py_i >= 0 {
                        let px = px_i as u32;
                        let py = py_i as u32;
                        if px < w && py < h {
                            let rgb = u32_to_rgb(pixels[(py * w + px) as usize]);
                            if rgb[0] == accent[0] && rgb[1] == accent[1] && rgb[2] == accent[2] {
                                found = true;
                                break;
                            }
                        }
                    }
                }
                if found { break; }
            }
            assert!(found,
                "BL3143: full-circle arc must have accent pixels at ({}, {})", tx, ty);
        }
    }

    // -- Full scenario: 10s timer → arc animation → capture ----------------

    #[test]
    fn bl3143_full_scenario_10s_timer_visual_feedback_and_capture() {
        let mut ts = TimerState::new();
        ts.set_option(TimerOption::TenSeconds);
        ts.set_audible_tick(false); // BL3143: visual-only, no tick sound

        let start = Instant::now();
        assert!(ts.start(start), "BL3143: timer must start successfully");
        assert!(ts.is_counting_down());

        // Verify ring fraction decreases linearly over time.
        let frac_start = ts.ring_fraction(start);
        assert!((frac_start - 1.0).abs() < 0.01, "BL3143: arc starts full");

        let frac_half = ts.ring_fraction(start + Duration::from_secs(5));
        assert!((frac_half - 0.5).abs() < 0.05, "BL3143: arc at 50% at halfway");

        // Tick through the countdown.
        let mut capture_tick = None;
        for i in 1..=11 {
            let result = ts.tick(start + Duration::from_secs(i));
            match result {
                TimerTickResult::Tick { play_sound, remaining } => {
                    assert!(!play_sound, "BL3143: no sound in visual-only mode");
                    assert!(remaining > 0);
                }
                TimerTickResult::Capture => {
                    capture_tick = Some(i);
                    break;
                }
                TimerTickResult::Idle => {
                    panic!("BL3143: unexpected Idle during countdown at tick {}", i);
                }
            }
        }

        assert_eq!(capture_tick, Some(10),
            "BL3143: shutter must fire at exactly 10.0s (±0.1s tolerance)");

        // After capture, timer should be stopped.
        assert!(!ts.is_counting_down(),
            "BL3143: timer must stop after capture fires");
        assert_eq!(ts.ring_fraction(Instant::now()), 0.0,
            "BL3143: arc must disappear after capture");
    }
}

