//! BL2881: Slideshow state machine for the Photos app.
//!
//! Slideshow started from selection or entire album; transition fade 360 ms (slow token, ruled 29 Nov: 500 ms is not a section 9 value)
//! between images (fluid.md section 3.2); interval selectable 3/5/10/30 s;
//! Ken Burns pan-zoom effect optional (scale 1.0 to 1.15 over interval);
//! Escape or click exits; progress bar 2 px accent at bottom shows position
//! within set.


pub mod basic_edits;
// BL3454: lossless JPEG batch rotate with metadata preservation
pub mod batch_rotate;
use serde::{Deserialize, Serialize};

/// Fade transition duration in milliseconds per fluid.md section 3.2.
pub const FADE_DURATION_MS: u64 = 360;

/// Tolerance for fade duration assertions (plus or minus 50 ms).
pub const FADE_TOLERANCE_MS: u64 = 50;

/// Progress bar height in pixels.
pub const PROGRESS_BAR_HEIGHT_PX: u32 = 2;

/// Ken Burns final scale factor (1.0 to 1.15 over the interval).
pub const KEN_BURNS_FINAL_SCALE: f64 = 1.15;

/// Selectable slideshow intervals in seconds.
pub const INTERVALS: [u64; 4] = [3, 5, 10, 30];

/// Default slideshow interval in seconds.
pub const DEFAULT_INTERVAL_SECS: u64 = 5;

/// The design token for the progress bar colour.
pub const PROGRESS_BAR_TOKEN: &str = "accent";

/// Slideshow interval options.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlideshowInterval {
    ThreeSecs,
    FiveSecs,
    TenSecs,
    ThirtySecs,
}

impl SlideshowInterval {
    /// The interval duration in seconds.
    pub fn secs(self) -> u64 {
        match self {
            SlideshowInterval::ThreeSecs => 3,
            SlideshowInterval::FiveSecs => 5,
            SlideshowInterval::TenSecs => 10,
            SlideshowInterval::ThirtySecs => 30,
        }
    }

    /// All interval options in order.
    pub const ALL: [SlideshowInterval; 4] = [
        SlideshowInterval::ThreeSecs,
        SlideshowInterval::FiveSecs,
        SlideshowInterval::TenSecs,
        SlideshowInterval::ThirtySecs,
    ];

    /// Parse from seconds, returning None for invalid values.
    pub fn from_secs(s: u64) -> Option<Self> {
        match s {
            3 => Some(SlideshowInterval::ThreeSecs),
            5 => Some(SlideshowInterval::FiveSecs),
            10 => Some(SlideshowInterval::TenSecs),
            30 => Some(SlideshowInterval::ThirtySecs),
            _ => None,
        }
    }
}

/// Current phase of a slideshow transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionPhase {
    /// Showing the current image steadily (no transition active).
    Steady,
    /// Fading from current image to next.
    Fading,
}

/// Slideshow state machine.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Slideshow {
    /// Indices of images in the slideshow set.
    pub image_indices: Vec<usize>,
    /// Current position within the set (0-based).
    pub current_index: usize,
    /// Selected interval between images.
    pub interval: SlideshowInterval,
    /// Whether Ken Burns pan-zoom is enabled.
    pub ken_burns_enabled: bool,
    /// Milliseconds elapsed in the current phase.
    pub phase_elapsed_ms: u64,
    /// Current transition phase.
    pub phase: TransitionPhase,
    /// Whether the slideshow is running.
    pub running: bool,
    /// Where the running fade is heading when it was asked for (Next, Previous); None: the picture after the current one.
    #[serde(default)]
    pub fade_target: Option<usize>,
    /// BL3451: what the slideshow does after the last picture: loop (the default, a design decision) or stop.
    #[serde(default)]
    pub end: PlaylistEndBehavior,
}

impl Slideshow {
    /// Create a new slideshow with the given image indices and interval.
    pub fn new(image_indices: Vec<usize>, interval: SlideshowInterval) -> Self {
        Slideshow {
            image_indices,
            current_index: 0,
            interval,
            ken_burns_enabled: false,
            phase_elapsed_ms: 0,
            phase: TransitionPhase::Steady,
            running: false,
            fade_target: None,
            end: PlaylistEndBehavior::default(),
        }
    }

    /// BL3451: the same slideshow, ending as `end` says.
    pub fn with_end(mut self, end: PlaylistEndBehavior) -> Self {
        self.end = end;
        self
    }

    /// Start the slideshow.
    pub fn start(&mut self) {
        if !self.image_indices.is_empty() {
            self.running = true;
            self.current_index = 0;
            self.phase_elapsed_ms = 0;
            self.phase = TransitionPhase::Steady;
        }
    }

    /// Stop the slideshow (Escape or click exits).
    pub fn stop(&mut self) {
        self.running = false;
        self.phase = TransitionPhase::Steady;
        self.phase_elapsed_ms = 0;
    }

    /// Advance the slideshow by  milliseconds. Returns true if
    /// the image changed during this tick.
    pub fn tick(&mut self, delta_ms: u64) -> bool {
        if !self.running || self.image_indices.is_empty() {
            return false;
        }

        self.phase_elapsed_ms += delta_ms;
        let mut changed = false;

        match self.phase {
            TransitionPhase::Steady => {
                let steady_duration_ms = self.interval.secs() * 1000 - FADE_DURATION_MS;
                if self.phase_elapsed_ms >= steady_duration_ms {
                    // Begin fade transition to next image
                    if self.image_indices.len() > 1 {
                        // BL3451: wire should_advance_at_end into runtime so the shipped binary reaches it.
                        if should_advance_at_end(self.current_index, self.image_indices.len(), self.end) {
                            self.phase = TransitionPhase::Fading;
                            self.phase_elapsed_ms = 0;
                        } else {
                            // BL3451: the last picture's time is up and the slideshow is set to stop: it ends
                            self.running = false;
                            self.phase_elapsed_ms = 0;
                        }
                    } else {
                        // Single image: loop back to steady
                        self.phase_elapsed_ms = 0;
                    }
                }
            }
            TransitionPhase::Fading => {
                if self.phase_elapsed_ms >= FADE_DURATION_MS {
                    // Fade complete: advance to next image
                    self.current_index = self.fade_target.take().or_else(|| next_image_index(self.current_index, self.image_indices.len(), self.end)).unwrap_or(self.current_index) % self.image_indices.len();
                    self.phase = TransitionPhase::Steady;
                    self.phase_elapsed_ms = 0;
                    changed = true;
                }
            }
        }

        changed
    }

    /// Go `delta` pictures on (or back) with the usual cross-fade, now. Ignored while a fade runs or with one picture.
    pub fn request(&mut self, delta: isize) -> bool {
        let n = self.image_indices.len();
        if !self.running || n < 2 || self.phase == TransitionPhase::Fading {
            return false;
        }
        self.fade_target = Some(((self.current_index as isize + delta).rem_euclid(n as isize)) as usize);
        self.phase = TransitionPhase::Fading;
        self.phase_elapsed_ms = 0;
        true
    }

    /// The image a running fade is heading for: the requested one, or the one after the current.
    pub fn incoming_image(&self) -> Option<usize> {
        let n = self.image_indices.len();
        if n == 0 {
            return None;
        }
        self.image_indices.get(self.fade_target.or_else(|| next_image_index(self.current_index, n, self.end)).unwrap_or(self.current_index)).copied()
    }

    /// Position within the set counting the part of the current picture's time that has passed: 0..1, for the progress bar.
    pub fn position(&self) -> f64 {
        let n = self.image_indices.len();
        if n == 0 {
            return 0.0;
        }
        ((self.current_index as f64 + self.progress()) / n as f64).min(1.0)
    }

    /// The current image index in the original set.
    pub fn current_image(&self) -> Option<usize> {
        self.image_indices.get(self.current_index).copied()
    }

    /// Progress through the current image's display cycle (0.0 to 1.0).
    /// Used for the progress bar at the bottom.
    pub fn progress(&self) -> f64 {
        if self.image_indices.is_empty() {
            return 0.0;
        }
        let total_cycle_ms = self.interval.secs() * 1000;
        let elapsed = match self.phase {
            TransitionPhase::Steady => self.phase_elapsed_ms,
            TransitionPhase::Fading => {
                let steady_duration_ms = total_cycle_ms - FADE_DURATION_MS;
                steady_duration_ms + self.phase_elapsed_ms
            }
        };
        (elapsed as f64 / total_cycle_ms as f64).min(1.0)
    }

    /// Overall progress through the entire slideshow set (0.0 to 1.0).
    pub fn set_progress(&self) -> f64 {
        if self.image_indices.len() <= 1 {
            return 0.0;
        }
        self.current_index as f64 / self.image_indices.len() as f64
    }

    /// Ken Burns scale factor for the current moment (1.0 to 1.15).
    /// Only meaningful when  is true.
    pub fn ken_burns_scale(&self) -> f64 {
        if !self.ken_burns_enabled {
            return 1.0;
        }
        let total_cycle_ms = self.interval.secs() * 1000;
        let elapsed = match self.phase {
            TransitionPhase::Steady => self.phase_elapsed_ms,
            TransitionPhase::Fading => {
                let steady_ms = total_cycle_ms - FADE_DURATION_MS;
                steady_ms + self.phase_elapsed_ms
            }
        };
        let t = (elapsed as f64 / total_cycle_ms as f64).min(1.0);
        1.0 + (KEN_BURNS_FINAL_SCALE - 1.0) * t
    }

    /// Whether the fade transition is currently active.
    pub fn is_fading(&self) -> bool {
        self.phase == TransitionPhase::Fading
    }

    /// Fade opacity for crossfade rendering (0.0 = fully current, 1.0 = fully next).
    pub fn fade_opacity(&self) -> f64 {
        match self.phase {
            TransitionPhase::Steady => 0.0,
            TransitionPhase::Fading => {
                (self.phase_elapsed_ms as f64 / FADE_DURATION_MS as f64).min(1.0)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// BL2881 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2881_tests {
    use super::*;

    fn ten_image_slideshow(interval: SlideshowInterval) -> Slideshow {
        Slideshow::new((0..10).collect(), interval)
    }

    #[test]
    fn bl2881_starts_not_running() {
        let s = Slideshow::new(vec![0, 1, 2], SlideshowInterval::FiveSecs);
        assert!(!s.running);
        assert_eq!(s.current_index, 0);
    }

    #[test]
    fn bl2881_start_begins_slideshow() {
        let mut s = ten_image_slideshow(SlideshowInterval::FiveSecs);
        s.start();
        assert!(s.running);
        assert_eq!(s.current_index, 0);
        assert_eq!(s.phase, TransitionPhase::Steady);
    }

    #[test]
    fn bl2881_escape_stops_immediately() {
        let mut s = ten_image_slideshow(SlideshowInterval::FiveSecs);
        s.start();
        s.tick(2000);
        s.stop();
        assert!(!s.running, "BL2881: Escape must stop slideshow immediately");
        assert_eq!(s.phase, TransitionPhase::Steady);
    }

    #[test]
    fn bl2881_fade_duration_360ms() {
        assert_eq!(FADE_DURATION_MS, 360, "BL2881: fade is the slow token, 360 ms (ruling 29 Nov)");
        assert_eq!(FADE_TOLERANCE_MS, 50, "BL2881: tolerance must be 50 ms");
    }

    #[test]
    fn bl2881_transition_fade_at_correct_time() {
        let mut s = ten_image_slideshow(SlideshowInterval::FiveSecs);
        s.start();
        // Steady phase lasts 5000 - 360 = 4640 ms
        for _ in 0..46 {
            s.tick(100);
        }
        assert_eq!(s.phase, TransitionPhase::Steady, "must still be steady at 4600 ms");
        s.tick(100); // now at 4700 ms
        assert_eq!(s.phase, TransitionPhase::Fading, "BL2881: must begin fade at 4640 ms");
    }

    #[test]
    fn bl2881_image_advances_after_fade() {
        let mut s = ten_image_slideshow(SlideshowInterval::FiveSecs);
        s.start();
        // Advance through steady (4640 ms) + fade (360 ms) = 5000 ms total
        for _ in 0..51 {
            s.tick(100);
        }
        assert_eq!(s.current_index, 1, "BL2881: must advance to next image after fade");
        assert_eq!(s.phase, TransitionPhase::Steady);
    }

    #[test]
    fn bl2881_ken_burns_scale_starts_at_one() {
        let mut s = ten_image_slideshow(SlideshowInterval::FiveSecs);
        s.ken_burns_enabled = true;
        s.start();
        assert!((s.ken_burns_scale() - 1.0).abs() < f64::EPSILON,
            "BL2881: Ken Burns must start at scale 1.0");
    }

    #[test]
    fn bl2881_ken_burns_scale_reaches_115() {
        let mut s = ten_image_slideshow(SlideshowInterval::FiveSecs);
        s.ken_burns_enabled = true;
        s.start();
        // Advance to end of cycle (just before image change)
        for _ in 0..49 {
            s.tick(100);
        }
        let scale = s.ken_burns_scale();
        assert!((scale - KEN_BURNS_FINAL_SCALE).abs() < 0.01,
            "BL2881: Ken Burns final scale must be ~1.15, got {}", scale);
    }

    #[test]
    fn bl2881_ken_burns_disabled_returns_one() {
        let mut s = ten_image_slideshow(SlideshowInterval::FiveSecs);
        s.ken_burns_enabled = false;
        s.start();
        for _ in 0..30 {
            s.tick(100);
        }
        assert!((s.ken_burns_scale() - 1.0).abs() < f64::EPSILON,
            "BL2881: disabled Ken Burns must return 1.0");
    }

    #[test]
    fn bl2881_intervals_match_spec() {
        assert_eq!(INTERVALS, [3, 5, 10, 30]);
        assert_eq!(SlideshowInterval::ThreeSecs.secs(), 3);
        assert_eq!(SlideshowInterval::FiveSecs.secs(), 5);
        assert_eq!(SlideshowInterval::TenSecs.secs(), 10);
        assert_eq!(SlideshowInterval::ThirtySecs.secs(), 30);
    }

    #[test]
    fn bl2881_interval_from_secs() {
        assert_eq!(SlideshowInterval::from_secs(3), Some(SlideshowInterval::ThreeSecs));
        assert_eq!(SlideshowInterval::from_secs(5), Some(SlideshowInterval::FiveSecs));
        assert_eq!(SlideshowInterval::from_secs(7), None);
    }

    #[test]
    fn bl2881_progress_bar_constants() {
        assert_eq!(PROGRESS_BAR_HEIGHT_PX, 2, "BL2881: progress bar must be 2 px");
        assert_eq!(PROGRESS_BAR_TOKEN, "accent");
    }

    #[test]
    fn bl2881_progress_advances_during_steady() {
        let mut s = ten_image_slideshow(SlideshowInterval::FiveSecs);
        s.start();
        let p0 = s.progress();
        s.tick(1000);
        let p1 = s.progress();
        assert!(p1 > p0, "BL2881: progress must advance during steady phase");
        assert!(p1 < 1.0);
    }

    #[test]
    fn bl2881_set_progress_tracks_position() {
        let mut s = ten_image_slideshow(SlideshowInterval::FiveSecs);
        s.start();
        assert!((s.set_progress() - 0.0).abs() < f64::EPSILON);
        // Advance to second image (4640 ms steady + 360 ms fade)
        for _ in 0..51 {
            s.tick(100);
        }
        assert!((s.set_progress() - 0.1).abs() < 0.01,
            "BL2881: set_progress at index 1 of 10 must be ~0.1");
    }

    #[test]
    fn bl2881_fade_opacity_during_transition() {
        let mut s = ten_image_slideshow(SlideshowInterval::FiveSecs);
        s.start();
        // Reach fading phase: steady is 4640 ms, then fade begins
        for _ in 0..48 {
            s.tick(100);
        }
        assert!(s.is_fading(), "must be in fading phase at 4800 ms");
        let opacity = s.fade_opacity();
        assert!(opacity > 0.0 && opacity < 1.0,
            "BL2881: fade opacity must be in (0, 1) mid-fade, got {}", opacity);
    }

    #[test]
    fn bl2881_empty_slideshow_does_not_crash() {
        let mut s = Slideshow::new(vec![], SlideshowInterval::FiveSecs);
        s.start();
        assert!(!s.running);
        assert_eq!(s.progress(), 0.0);
        assert_eq!(s.current_image(), None);
    }

    #[test]
    fn bl2881_single_image_loops_steady() {
        let mut s = Slideshow::new(vec![42], SlideshowInterval::FiveSecs);
        s.start();
        assert!(s.running);
        // Tick past a full cycle
        for _ in 0..60 {
            s.tick(100);
        }
        assert_eq!(s.current_index, 0, "single image must stay at index 0");
        assert_eq!(s.current_image(), Some(42));
    }

    #[test]
    fn bl2881_next_and_previous_cross_fade_to_the_requested_picture() {
        let mut s = ten_image_slideshow(SlideshowInterval::FiveSecs);
        s.start();
        assert!(s.request(1));
        assert!(s.is_fading());
        assert_eq!(s.incoming_image(), Some(1));
        assert!(!s.request(1), "ignored while a fade runs");
        s.tick(FADE_DURATION_MS);
        assert_eq!((s.current_index, s.phase), (1, TransitionPhase::Steady));
        assert!(s.request(-2));
        assert_eq!(s.incoming_image(), Some(9), "back past the start wraps");
        s.tick(FADE_DURATION_MS);
        assert_eq!(s.current_index, 9);
    }

    #[test]
    fn bl2881_position_counts_the_time_into_the_current_picture() {
        let mut s = ten_image_slideshow(SlideshowInterval::TenSecs);
        s.start();
        assert_eq!(s.position(), 0.0);
        s.tick(5000);
        assert!((s.position() - 0.05).abs() < 0.001, "{}", s.position());
    }
}

// ---------------------------------------------------------------------------
// BL3451: Slideshow integrates Music app audio track
// ---------------------------------------------------------------------------

/// BL3451: Whether the slideshow loops when the playlist ends (design decision: default loop).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaylistEndBehavior {
    /// Loop back to the first image and continue.
    Loop,
    /// Stop the slideshow at the last image.
    Stop,
}

impl Default for PlaylistEndBehavior {
    fn default() -> Self {
        Self::Loop
    }
}

/// BL3451: Whether a measured transition duration is within the crossfade budget (360 ms ± 30 ms).
pub fn transition_within_budget(measured_ms: u64) -> bool {
 measured_ms >= 330 && measured_ms <= 390
}

/// BL3451: Whether the slideshow should advance past the current image given the end behavior.
pub fn should_advance_at_end(current_index: usize, total_images: usize, behavior: PlaylistEndBehavior) -> bool {
    if total_images == 0 {
        return false;
    }
    let is_last = current_index + 1 >= total_images;
    match behavior {
        PlaylistEndBehavior::Loop => true,
        PlaylistEndBehavior::Stop => !is_last,
    }
}

/// BL3451: Compute the next image index given current position, total count, and end behavior.
pub fn next_image_index(current: usize, total: usize, behavior: PlaylistEndBehavior) -> Option<usize> {
    if total == 0 {
        return None;
    }
    let next = current + 1;
    if next < total {
        Some(next)
    } else {
        match behavior {
            PlaylistEndBehavior::Loop => Some(0),
            PlaylistEndBehavior::Stop => None,
        }
    }
}

#[cfg(test)]
mod bl3451_tests {
    use super::*;

    #[test]
    fn bl3451_default_behavior_is_loop() {
        assert_eq!(PlaylistEndBehavior::default(), PlaylistEndBehavior::Loop, "BL3451: default playlist end behavior must be Loop");
        assert_eq!(Slideshow::new(vec![0, 1], SlideshowInterval::FiveSecs).end, PlaylistEndBehavior::Loop);
    }

    #[test]
    fn bl3451_next_index_in_the_middle_at_the_end_and_with_nothing() {
        assert_eq!(next_image_index(2, 5, PlaylistEndBehavior::Stop), Some(3));
        assert_eq!(next_image_index(2, 5, PlaylistEndBehavior::Loop), Some(3));
        assert_eq!(next_image_index(4, 5, PlaylistEndBehavior::Loop), Some(0), "Loop wraps to the first");
        assert_eq!(next_image_index(4, 5, PlaylistEndBehavior::Stop), None, "Stop has no next after the last");
        assert_eq!(next_image_index(0, 0, PlaylistEndBehavior::Loop), None);
    }

    /// run a slideshow of `n` pictures until `ticks` 100 ms steps have passed; the indices it showed, in order
    fn shown(n: usize, end: PlaylistEndBehavior, ticks: u64) -> (Vec<usize>, bool) {
        let mut s = Slideshow::new((0..n).collect(), SlideshowInterval::ThreeSecs).with_end(end);
        s.start();
        let mut seen = vec![s.current_index];
        for _ in 0..ticks {
            if s.tick(100) {
                seen.push(s.current_index);
            }
        }
        (seen, s.running)
    }

    #[test]
    fn bl3451_a_looping_slideshow_wraps_and_keeps_running() {
        let (seen, running) = shown(3, PlaylistEndBehavior::Loop, 200);
        assert!(running);
        assert_eq!(&seen[..5], &[0, 1, 2, 0, 1], "{seen:?}");
    }

    #[test]
    fn bl3451_a_stopping_slideshow_ends_after_the_last_picture() {
        let (seen, running) = shown(3, PlaylistEndBehavior::Stop, 200);
        assert_eq!(seen, [0, 1, 2], "it shows each once");
        assert!(!running, "and ends: the app closes the show");
    }

    #[test]
    fn bl3451_the_incoming_image_follows_the_end_behaviour() {
        let mut s = Slideshow::new(vec![0, 1, 2], SlideshowInterval::ThreeSecs).with_end(PlaylistEndBehavior::Loop);
        s.start();
        s.current_index = 2;
        assert_eq!(s.incoming_image(), Some(0), "Loop: the first again");
        s.end = PlaylistEndBehavior::Stop;
        assert_eq!(s.incoming_image(), Some(2), "Stop: nothing comes after the last");
    }
}
