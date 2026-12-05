//! OR4: Tempo frame clock and scene-driven VRR.
//!
//! Tempo is the display clock (§6 of the Orbit design). There is one clock per
//! output and one master clock for the session. This module implements:
//!
//! - Per-output tick at the display's current refresh interval
//! - Master tick from the primary input device's output (or highest refresh)
//! - Present deadline: tick minus composition time minus safety margin
//! - Phase callbacks in priority order: InputFlush → Animation → LayoutCommit → Raster → Present
//! - Skip rule: a tick whose previous frame has not retired is skipped, not queued
//! - Scene-driven VRR: interval choice based on scene condition
//! - Cadence matching for 24/25/30/48/50 fps content
//! - Low-latency mode during drags and scrolls
//!
//! All types are pure data structures with no I/O or threading; the compositor's
//! main loop drives them. Unit tests cover every contract without requiring a
//! display backend.

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Phase budget constants (§6.2)
// ---------------------------------------------------------------------------

/// Phase budgets at 60 Hz (16.7 ms total).
pub mod budget_60hz {
    use super::Duration;
    pub const INPUT_FLUSH: Duration = Duration::from_micros(500);
    pub const ANIMATION: Duration = Duration::from_micros(1_500);
    pub const LAYOUT_COMMIT: Duration = Duration::from_micros(2_000);
    pub const RASTER: Duration = Duration::from_micros(10_000);
    pub const PRESENT: Duration = Duration::from_micros(1_000);
    pub const SAFETY_MARGIN: Duration = Duration::from_micros(1_700);
}

/// Phase budgets at 120 Hz (8.3 ms total).
pub mod budget_120hz {
    use super::Duration;
    pub const INPUT_FLUSH: Duration = Duration::from_micros(300);
    pub const ANIMATION: Duration = Duration::from_micros(800);
    pub const LAYOUT_COMMIT: Duration = Duration::from_micros(1_000);
    pub const RASTER: Duration = Duration::from_micros(5_200);
    pub const PRESENT: Duration = Duration::from_micros(500);
    pub const SAFETY_MARGIN: Duration = Duration::from_micros(500);
}

// ---------------------------------------------------------------------------
// VRR / scene-driven interval selection (§6.3)
// ---------------------------------------------------------------------------

/// The scene condition that drives variable refresh interval choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneCondition {
    /// Continuous animation (video, scrolling, cursor motion): fastest supported interval.
    ContinuousAnimation,
    /// Static content: slowest supported interval.
    Static,
    /// One-shot animation then static: fast during, slow after settle.
    TransientAnimation,
    /// Content authored at a fixed cadence: interval that divides the content cadence.
    FixedCadence { fps: u32 },
}

/// A display's supported refresh range for VRR.
#[derive(Debug, Clone, Copy)]
pub struct VrrRange {
    /// Minimum refresh rate in Hz (slowest interval).
    pub min_hz: u32,
    /// Maximum refresh rate in Hz (fastest interval).
    pub max_hz: u32,
}

impl VrrRange {
    /// The fastest interval this range supports.
    pub fn fastest_interval(&self) -> Duration {
        if self.max_hz == 0 {
            return Duration::from_millis(16);
        }
        Duration::from_nanos(1_000_000_000 / self.max_hz as u64)
    }

    /// The slowest interval this range supports.
    pub fn slowest_interval(&self) -> Duration {
        if self.min_hz == 0 {
            return Duration::from_millis(16);
        }
        Duration::from_nanos(1_000_000_000 / self.min_hz as u64)
    }

    /// Choose the interval for a given scene condition (§6.3).
    pub fn interval_for_scene(&self, scene: SceneCondition) -> Duration {
        match scene {
            SceneCondition::ContinuousAnimation => self.fastest_interval(),
            SceneCondition::Static => self.slowest_interval(),
            SceneCondition::TransientAnimation => self.fastest_interval(),
            SceneCondition::FixedCadence { fps } => {
                // Pick an interval that evenly divides the content cadence to avoid judder.
                // For 24 fps on a 60-144 Hz display: 1000/24 ≈ 41.67 ms; clamp to range.
                let ideal_ns = if fps > 0 {
                    1_000_000_000u64 / fps as u64
                } else {
                    self.fastest_interval().as_nanos() as u64
                };
                let ideal = Duration::from_nanos(ideal_ns);
                if ideal < self.fastest_interval() {
                    self.fastest_interval()
                } else if ideal > self.slowest_interval() {
                    self.slowest_interval()
                } else {
                    ideal
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Cadence matching (§6.4)
// ---------------------------------------------------------------------------

/// Known content cadences that benefit from cadence matching.
pub const CADENCE_FPS: &[u32] = &[24, 25, 30, 48, 50];

/// Compute the presentation cadence for content at `content_fps` on a display
/// running at `display_hz`. Returns the number of display frames per content
/// frame (the repeat count), chosen to minimise judder by keeping repeats even.
///
/// For example, 24 fps on 60 Hz: 60/24 = 2.5 → alternate 2 and 3 repeats
/// (the classic 3:2 pulldown). This function returns the *base* repeat count;
/// the caller alternates when there is a remainder.
pub fn cadence_repeat_count(content_fps: u32, display_hz: u32) -> u32 {
    if content_fps == 0 || display_hz == 0 {
        return 1;
    }
    display_hz / content_fps
}

/// Whether the cadence requires alternating repeat counts (judder-prone).
pub fn cadence_needs_alternation(content_fps: u32, display_hz: u32) -> bool {
    if content_fps == 0 || display_hz == 0 {
        return false;
    }
    !display_hz.is_multiple_of(content_fps)
}

// ---------------------------------------------------------------------------
// Low-latency mode (§6.3)
// ---------------------------------------------------------------------------

/// Low-latency mode shortens the interval during direct manipulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LatencyMode {
    /// Normal pacing: use the scene-driven interval.
    Normal,
    /// Low-latency: prefer the fast end of the VRR range during drags/scrolls.
    LowLatency,
}

// ---------------------------------------------------------------------------
// Frame phases (§6.1)
// ---------------------------------------------------------------------------

/// The ordered phases of a single frame tick (§6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FramePhase {
    /// Deliver pending events before animation reads state.
    InputFlush,
    /// Advance all running animations in one pass.
    Animation,
    /// Pane's layout transaction, fence-aware.
    LayoutCommit,
    /// GPU raster work, scales with damage area.
    Raster,
    /// Mode-dependent present to scanout.
    Present,
}

impl FramePhase {
    /// All phases in execution order.
    pub const ALL: [FramePhase; 5] = [
        FramePhase::InputFlush,
        FramePhase::Animation,
        FramePhase::LayoutCommit,
        FramePhase::Raster,
        FramePhase::Present,
    ];
}

// ---------------------------------------------------------------------------
// Missed-frame repair (§6.5)
// ---------------------------------------------------------------------------

/// Why a frame was missed, for diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissCause {
    /// Raster exceeded its budget.
    RasterOverrun,
    /// Client fence arrived late.
    LateClientFence,
    /// Present missed the vblank.
    PresentMissed,
    /// GPU stall detected.
    GpuStall,
}

/// Repair strategy for a missed frame (§6.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissRepair {
    /// Drop material tier, reuse shadow cache, skip non-essential overlays.
    ReduceWork,
    /// Hold the previous frame for the affected surface only.
    HoldPrevious,
    /// Carry the frame to the next tick; no double-present.
    CarryToNextTick,
    /// Reduce concurrent passes; mark device degraded if persistent.
    ReduceConcurrency,
}

impl MissCause {
    /// The repair strategy for this cause (§6.5).
    pub fn repair(self) -> MissRepair {
        match self {
            MissCause::RasterOverrun => MissRepair::ReduceWork,
            MissCause::LateClientFence => MissRepair::HoldPrevious,
            MissCause::PresentMissed => MissRepair::CarryToNextTick,
            MissCause::GpuStall => MissRepair::ReduceConcurrency,
        }
    }
}

// ---------------------------------------------------------------------------
// Output clock
// ---------------------------------------------------------------------------

/// Per-output frame clock state.
#[derive(Debug)]
pub struct OutputClock {
    /// The output's identifier (matches the compositor's output index).
    pub output_id: usize,
    /// Current refresh interval (may change under VRR).
    pub interval: Duration,
    /// VRR range, if the output supports variable refresh.
    pub vrr_range: Option<VrrRange>,
    /// Current scene condition driving interval choice.
    pub scene: SceneCondition,
    /// Current latency mode.
    pub latency_mode: LatencyMode,
    /// Whether the previous frame has been retired (presented and acknowledged).
    pub previous_retired: bool,
    /// Last tick instant.
    pub last_tick: Option<Instant>,
    /// Number of frames presented on this output.
    pub frames_presented: u64,
    /// Number of ticks skipped because the previous frame had not retired.
    pub ticks_skipped: u64,
}

impl OutputClock {
    /// Create a new output clock with a fixed refresh rate.
    pub fn new(output_id: usize, hz: u32) -> Self {
        let interval = if hz > 0 {
            Duration::from_nanos(1_000_000_000 / hz as u64)
        } else {
            Duration::from_millis(16)
        };
        Self {
            output_id,
            interval,
            vrr_range: None,
            scene: SceneCondition::Static,
            latency_mode: LatencyMode::Normal,
            previous_retired: true,
            last_tick: None,
            frames_presented: 0,
            ticks_skipped: 0,
        }
    }

    /// Create a new output clock with VRR support.
    pub fn new_vrr(output_id: usize, range: VrrRange) -> Self {
        let interval = range.fastest_interval();
        Self {
            output_id,
            interval,
            vrr_range: Some(range),
            scene: SceneCondition::Static,
            latency_mode: LatencyMode::Normal,
            previous_retired: true,
            last_tick: None,
            frames_presented: 0,
            ticks_skipped: 0,
        }
    }

    /// Update the scene condition and recompute the interval (§6.3).
    pub fn set_scene(&mut self, scene: SceneCondition) {
        self.scene = scene;
        self.recompute_interval();
    }

    /// Enter or exit low-latency mode (§6.3).
    pub fn set_latency_mode(&mut self, mode: LatencyMode) {
        self.latency_mode = mode;
        self.recompute_interval();
    }

    /// Mark the previous frame as retired (presented and acknowledged).
    pub fn retire_previous(&mut self) {
        self.previous_retired = true;
    }

    /// Record a tick. Returns `true` if the tick should be processed, `false`
    /// if it should be skipped because the previous frame has not retired (§6.1).
    pub fn tick(&mut self, now: Instant) -> bool {
        if !self.previous_retired {
            // Skip rule: a tick whose previous frame has not been retired is
            // skipped, not queued.
            self.ticks_skipped += 1;
            return false;
        }
        self.previous_retired = false;
        self.last_tick = Some(now);
        true
    }

    /// Record that a frame was successfully presented.
    pub fn frame_presented(&mut self) {
        self.frames_presented += 1;
    }

    /// Compute the present deadline for the current interval: tick minus
    /// composition time minus safety margin (§6.1).
    pub fn present_deadline(
        &self,
        composition_time: Duration,
        safety_margin: Duration,
    ) -> Duration {
        self.interval
            .saturating_sub(composition_time)
            .saturating_sub(safety_margin)
    }

    fn recompute_interval(&mut self) {
        if let Some(range) = self.vrr_range {
            if self.latency_mode == LatencyMode::LowLatency {
                // Low-latency mode: prefer the fast end of the range (§6.3).
                self.interval = range.fastest_interval();
            } else {
                self.interval = range.interval_for_scene(self.scene);
            }
        }
        // Fixed-rate outputs keep their original interval.
    }
}

// ---------------------------------------------------------------------------
// Session master clock
// ---------------------------------------------------------------------------

/// The session master clock selects one output as the pacing authority (§6.1).
#[derive(Debug)]
pub struct MasterClock {
    /// Index into the outputs slice of the master output.
    pub master_output: usize,
}

impl MasterClock {
    /// Select the master output: the one that owns the primary input device,
    /// or the highest refresh rate if no input device is bound (§6.1).
    pub fn select(outputs: &[OutputClock], primary_input_output: Option<usize>) -> Self {
        if let Some(idx) = primary_input_output {
            if idx < outputs.len() {
                return Self { master_output: idx };
            }
        }
        // Fall back to the output with the shortest interval (highest refresh).
        let mut best = 0;
        for (i, o) in outputs.iter().enumerate() {
            if o.interval < outputs[best].interval {
                best = i;
            }
        }
        Self {
            master_output: best,
        }
    }

    /// The master tick interval.
    pub fn interval(&self, outputs: &[OutputClock]) -> Duration {
        outputs[self.master_output].interval
    }
}

// ---------------------------------------------------------------------------
// Display link and frame-rate range (fluid.md section 8, BL1545)
// ---------------------------------------------------------------------------

/// A client's declared frame-rate range: the rates it can use and the one it prefers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameRateRange {
    pub min_hz: u32,
    pub max_hz: u32,
    /// the rate the client would like; None means "as fast as the range allows"
    pub preferred_hz: Option<u32>,
}

/// What a client declares to the pacing server: its range and its latency budget (direct manipulation declares a
/// small one, video and animation a larger one: the same two fields express both trades).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClientPacing {
    pub range: FrameRateRange,
    pub latency_budget: Duration,
}

/// The display-link callback a client receives each frame: when this tick happened, how long a frame is at the rate it
/// was granted, and when the frame it renders will reach the screen. All on the display clock (one clock, rule 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayLinkCallback {
    pub timestamp: Duration,
    pub duration: Duration,
    pub target_presentation: Duration,
}

impl DisplayLinkCallback {
    /// The latest moment rendering may finish: `target presentation - render time - latency budget` (rule 1: work
    /// backwards from presentation).
    pub fn deadline(&self, render_time: Duration, latency_budget: Duration) -> Duration {
        self.target_presentation.saturating_sub(render_time).saturating_sub(latency_budget)
    }
}

/// The rates an output can serve a client: a fixed output serves its refresh rate divided by a whole number (a 120 Hz
/// output gives 120, 60, 40, 30, 24, ...); a variable-refresh output serves any rate in its range.
fn output_serves(range: Option<VrrRange>, hz: u32, rate: u32) -> bool {
    match range {
        Some(r) => rate >= r.min_hz && rate <= r.max_hz,
        None => rate > 0 && hz % rate == 0,
    }
}

/// Arbitration: the rate this client is served at on this output. The client's range says what it can use; the server
/// picks the achievable rate nearest the client's preference (or the highest achievable when there is none). A range the
/// output cannot meet at all is served at the output's own rate: the client is never refused.
pub fn arbitrate(pacing: &FrameRateRange, output_hz: u32, vrr: Option<VrrRange>) -> u32 {
    let output_max = vrr.map(|r| r.max_hz).unwrap_or(output_hz);
    let (lo, hi) = (pacing.min_hz.max(1), pacing.max_hz.max(1).min(output_max));
    let want = pacing.preferred_hz.unwrap_or(hi).clamp(lo, hi.max(lo));
    let mut best: Option<u32> = None;
    for rate in lo..=hi {
        if !output_serves(vrr, output_hz, rate) {
            continue;
        }
        let better = match best {
            None => true,
            Some(b) => (rate as i64 - want as i64).abs() < (b as i64 - want as i64).abs(),
        };
        if better {
            best = Some(rate);
        }
    }
    best.unwrap_or_else(|| match vrr {
        // the client wants less than the panel can slow down to: the panel's slowest rate is the nearest it can give
        Some(r) if pacing.max_hz < r.min_hz => r.min_hz,
        _ => output_max,
    })
}

/// A client's display link on one output: callbacks on the display clock at the granted rate.
#[derive(Debug, Clone, Copy)]
pub struct DisplayLink {
    pub granted_hz: u32,
    interval: Duration,
}

impl DisplayLink {
    pub fn new(pacing: &FrameRateRange, output_hz: u32, vrr: Option<VrrRange>) -> Self {
        let granted_hz = arbitrate(pacing, output_hz, vrr);
        DisplayLink { granted_hz, interval: Duration::from_nanos(1_000_000_000 / granted_hz.max(1) as u64) }
    }

    /// The callback for frame `n` (n = 0 is the first tick of the display clock): the frame rendered in response reaches
    /// the screen one granted interval after the tick.
    pub fn callback(&self, n: u64) -> DisplayLinkCallback {
        let timestamp = self.interval * n as u32;
        DisplayLinkCallback { timestamp, duration: self.interval, target_presentation: timestamp + self.interval }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // -- Phase ordering --

    #[test]
    fn or4_phases_are_ordered_input_first_present_last() {
        assert!(FramePhase::InputFlush < FramePhase::Animation);
        assert!(FramePhase::Animation < FramePhase::LayoutCommit);
        assert!(FramePhase::LayoutCommit < FramePhase::Raster);
        assert!(FramePhase::Raster < FramePhase::Present);
    }

    #[test]
    fn or4_all_phases_has_five_entries() {
        assert_eq!(FramePhase::ALL.len(), 5);
    }

    // -- Budget constants --

    #[test]
    fn or4_budget_60hz_sums_to_under_17ms() {
        let total = budget_60hz::INPUT_FLUSH
            + budget_60hz::ANIMATION
            + budget_60hz::LAYOUT_COMMIT
            + budget_60hz::RASTER
            + budget_60hz::PRESENT
            + budget_60hz::SAFETY_MARGIN;
        assert!(total <= Duration::from_millis(17));
    }

    #[test]
    fn or4_budget_120hz_sums_to_under_9ms() {
        let total = budget_120hz::INPUT_FLUSH
            + budget_120hz::ANIMATION
            + budget_120hz::LAYOUT_COMMIT
            + budget_120hz::RASTER
            + budget_120hz::PRESENT
            + budget_120hz::SAFETY_MARGIN;
        assert!(total <= Duration::from_millis(9));
    }

    // -- VRR range --

    #[test]
    fn or4_vrr_fastest_is_max_hz() {
        let r = VrrRange {
            min_hz: 48,
            max_hz: 144,
        };
        assert_eq!(
            r.fastest_interval(),
            Duration::from_nanos(1_000_000_000 / 144)
        );
    }

    #[test]
    fn or4_vrr_slowest_is_min_hz() {
        let r = VrrRange {
            min_hz: 48,
            max_hz: 144,
        };
        assert_eq!(
            r.slowest_interval(),
            Duration::from_nanos(1_000_000_000 / 48)
        );
    }

    #[test]
    fn or4_vrr_continuous_animation_uses_fastest() {
        let r = VrrRange {
            min_hz: 48,
            max_hz: 144,
        };
        assert_eq!(
            r.interval_for_scene(SceneCondition::ContinuousAnimation),
            r.fastest_interval()
        );
    }

    #[test]
    fn or4_vrr_static_uses_slowest() {
        let r = VrrRange {
            min_hz: 48,
            max_hz: 144,
        };
        assert_eq!(
            r.interval_for_scene(SceneCondition::Static),
            r.slowest_interval()
        );
    }

    #[test]
    fn or4_vrr_fixed_cadence_clamps_to_range() {
        let r = VrrRange {
            min_hz: 48,
            max_hz: 144,
        };
        // 24 fps → 41.67 ms, which is slower than min_hz (48 Hz = 20.83 ms).
        // Should clamp to slowest.
        let interval = r.interval_for_scene(SceneCondition::FixedCadence { fps: 24 });
        assert_eq!(interval, r.slowest_interval());
    }

    #[test]
    fn or4_vrr_fixed_cadence_within_range() {
        let r = VrrRange {
            min_hz: 30,
            max_hz: 120,
        };
        // 60 fps → 16.67 ms, within 8.33–33.33 ms range.
        let interval = r.interval_for_scene(SceneCondition::FixedCadence { fps: 60 });
        assert_eq!(interval, Duration::from_nanos(1_000_000_000 / 60));
    }

    // -- Cadence matching --

    #[test]
    fn or4_cadence_24_on_60_gives_base_repeat_2() {
        assert_eq!(cadence_repeat_count(24, 60), 2);
    }

    #[test]
    fn or4_cadence_24_on_60_needs_alternation() {
        assert!(cadence_needs_alternation(24, 60));
    }

    #[test]
    fn or4_cadence_30_on_60_no_alternation() {
        assert!(!cadence_needs_alternation(30, 60));
        assert_eq!(cadence_repeat_count(30, 60), 2);
    }

    #[test]
    fn or4_cadence_25_on_50_no_alternation() {
        assert!(!cadence_needs_alternation(25, 50));
        assert_eq!(cadence_repeat_count(25, 50), 2);
    }

    #[test]
    fn or4_cadence_zero_fps_returns_one() {
        assert_eq!(cadence_repeat_count(0, 60), 1);
        assert!(!cadence_needs_alternation(0, 60));
    }

    // -- Output clock skip rule --

    #[test]
    fn or4_skip_rule_skips_when_previous_not_retired() {
        let mut clk = OutputClock::new(0, 60);
        let now = Instant::now();
        // First tick: previous_retired starts true → accepted.
        assert!(clk.tick(now));
        // Second tick without retire: skipped.
        assert!(!clk.tick(now + Duration::from_millis(17)));
        assert_eq!(clk.ticks_skipped, 1);
    }

    #[test]
    fn or4_skip_rule_accepts_after_retire() {
        let mut clk = OutputClock::new(0, 60);
        let now = Instant::now();
        assert!(clk.tick(now));
        clk.retire_previous();
        assert!(clk.tick(now + Duration::from_millis(17)));
        assert_eq!(clk.ticks_skipped, 0);
    }

    #[test]
    fn or4_frame_presented_increments_counter() {
        let mut clk = OutputClock::new(0, 60);
        assert_eq!(clk.frames_presented, 0);
        clk.frame_presented();
        clk.frame_presented();
        assert_eq!(clk.frames_presented, 2);
    }

    // -- Present deadline --

    #[test]
    fn or4_present_deadline_subtracts_composition_and_safety() {
        let clk = OutputClock::new(0, 60);
        let comp = Duration::from_millis(12);
        let safety = Duration::from_millis(2);
        let deadline = clk.present_deadline(comp, safety);
        // 16 ms - 12 ms - 2 ms = 2 ms (approx, due to integer division).
        assert!(deadline <= Duration::from_millis(3));
        assert!(deadline >= Duration::from_millis(1));
    }

    // -- Scene-driven VRR --

    #[test]
    fn or4_set_scene_updates_interval() {
        let mut clk = OutputClock::new_vrr(
            0,
            VrrRange {
                min_hz: 48,
                max_hz: 144,
            },
        );
        assert_eq!(clk.interval, clk.vrr_range.unwrap().fastest_interval());
        clk.set_scene(SceneCondition::Static);
        assert_eq!(clk.interval, clk.vrr_range.unwrap().slowest_interval());
    }

    #[test]
    fn or4_low_latency_overrides_scene() {
        let mut clk = OutputClock::new_vrr(
            0,
            VrrRange {
                min_hz: 48,
                max_hz: 144,
            },
        );
        clk.set_scene(SceneCondition::Static);
        assert_eq!(clk.interval, clk.vrr_range.unwrap().slowest_interval());
        clk.set_latency_mode(LatencyMode::LowLatency);
        assert_eq!(clk.interval, clk.vrr_range.unwrap().fastest_interval());
    }

    #[test]
    fn or4_normal_mode_respects_scene_after_low_latency() {
        let mut clk = OutputClock::new_vrr(
            0,
            VrrRange {
                min_hz: 48,
                max_hz: 144,
            },
        );
        clk.set_latency_mode(LatencyMode::LowLatency);
        clk.set_scene(SceneCondition::Static);
        assert_eq!(clk.interval, clk.vrr_range.unwrap().fastest_interval());
        clk.set_latency_mode(LatencyMode::Normal);
        assert_eq!(clk.interval, clk.vrr_range.unwrap().slowest_interval());
    }

    // -- Fixed-rate output --

    #[test]
    fn or4_fixed_rate_keeps_interval_regardless_of_scene() {
        let mut clk = OutputClock::new(0, 60);
        let original = clk.interval;
        clk.set_scene(SceneCondition::ContinuousAnimation);
        assert_eq!(clk.interval, original);
    }

    // -- Master clock selection --

    #[test]
    fn or4_master_selects_primary_input_output() {
        let outputs = vec![OutputClock::new(0, 60), OutputClock::new(1, 144)];
        let mc = MasterClock::select(&outputs, Some(0));
        assert_eq!(mc.master_output, 0);
    }

    #[test]
    fn or4_master_falls_back_to_highest_refresh() {
        let outputs = vec![
            OutputClock::new(0, 60),
            OutputClock::new(1, 144),
            OutputClock::new(2, 120),
        ];
        let mc = MasterClock::select(&outputs, None);
        assert_eq!(mc.master_output, 1);
    }

    #[test]
    fn or4_master_ignores_out_of_bounds_primary() {
        let outputs = vec![OutputClock::new(0, 60)];
        let mc = MasterClock::select(&outputs, Some(99));
        assert_eq!(mc.master_output, 0);
    }

    #[test]
    fn or4_master_interval_matches_selected_output() {
        let outputs = vec![OutputClock::new(0, 60), OutputClock::new(1, 144)];
        let mc = MasterClock::select(&outputs, Some(1));
        assert_eq!(mc.interval(&outputs), outputs[1].interval);
    }

    // -- Miss repair --

    #[test]
    fn or4_raster_overrun_repairs_by_reducing_work() {
        assert_eq!(MissCause::RasterOverrun.repair(), MissRepair::ReduceWork);
    }

    #[test]
    fn or4_late_fence_repairs_by_holding_previous() {
        assert_eq!(
            MissCause::LateClientFence.repair(),
            MissRepair::HoldPrevious
        );
    }

    #[test]
    fn or4_present_missed_carries_to_next_tick() {
        assert_eq!(
            MissCause::PresentMissed.repair(),
            MissRepair::CarryToNextTick
        );
    }

    #[test]
    fn or4_gpu_stall_reduces_concurrency() {
        assert_eq!(MissCause::GpuStall.repair(), MissRepair::ReduceConcurrency);
    }

    // -- Known cadences --

    #[test]
    fn or4_known_cadences_include_standard_rates() {
        assert!(CADENCE_FPS.contains(&24));
        assert!(CADENCE_FPS.contains(&25));
        assert!(CADENCE_FPS.contains(&30));
        assert!(CADENCE_FPS.contains(&48));
        assert!(CADENCE_FPS.contains(&50));
    }

    // -----------------------------------------------------------------------
    // BL1204: VSync synchronization — frames align to display refresh rate
    // -----------------------------------------------------------------------

    /// BL1204: OutputClock interval matches the configured refresh rate —
    /// a 60 Hz output produces a ~16.67 ms interval, confirming frames
    /// align to the display vsync period.
    #[test]
    fn bl1204_output_clock_interval_matches_refresh_rate() {
        let clock_60 = OutputClock::new(0, 60);
        let expected_60 = Duration::from_nanos(1_000_000_000 / 60);
        assert_eq!(clock_60.interval, expected_60,
            "BL1204: 60 Hz output must have interval = 1e9/60 ns");

        let clock_144 = OutputClock::new(1, 144);
        let expected_144 = Duration::from_nanos(1_000_000_000 / 144);
        assert_eq!(clock_144.interval, expected_144,
            "BL1204: 144 Hz output must have interval = 1e9/144 ns");

        let clock_75 = OutputClock::new(2, 75);
        let expected_75 = Duration::from_nanos(1_000_000_000 / 75);
        assert_eq!(clock_75.interval, expected_75,
            "BL1204: 75 Hz output must have interval = 1e9/75 ns");
    }

    /// BL1204: tick fires at each vsync interval and skips when the
    /// previous frame has not retired — verifies frame pacing respects
    /// the display refresh boundary.
    #[test]
    fn bl1204_tick_fires_at_vsync_interval_skips_when_not_retired() {
        let mut clock = OutputClock::new(0, 60);
        let t0 = Instant::now();

        // First tick must fire (previous_retired starts true).
        assert!(clock.tick(t0), "BL1204: first tick must fire");
        assert!(!clock.previous_retired,
            "BL1204: after tick, previous_retired must be false");

        // Second tick without retire must be skipped.
        let t1 = t0 + clock.interval;
        assert!(!clock.tick(t1),
            "BL1204: tick without retire must be skipped");
        assert_eq!(clock.ticks_skipped, 1,
            "BL1204: ticks_skipped must increment on skip");

        // After retiring, next tick must fire.
        clock.retire_previous();
        let t2 = t0 + clock.interval * 2;
        assert!(clock.tick(t2),
            "BL1204: tick after retire must fire");
        assert_eq!(clock.ticks_skipped, 1,
            "BL1204: ticks_skipped must not increment on successful tick");
    }

    /// BL1204: present_deadline accounts for composition time and safety
    /// margin within the vsync interval — confirms the frame budget is
    /// correctly derived from the refresh rate.
    #[test]
    fn bl1204_present_deadline_derived_from_vsync_interval() {
        let clock = OutputClock::new(0, 60);
        let composition = Duration::from_millis(4);
        let safety = Duration::from_millis(2);
        let deadline = clock.present_deadline(composition, safety);

        // Deadline = interval - composition - safety.
        let expected = clock.interval.saturating_sub(composition).saturating_sub(safety);
        assert_eq!(deadline, expected,
            "BL1204: present_deadline must equal interval minus composition minus safety");
        assert!(deadline > Duration::ZERO,
            "BL1204: deadline must be positive for reasonable budgets");
    }

    /// BL1204: VRR output clock selects interval matching scene condition
    /// within the supported refresh range — continuous animation uses
    /// fastest interval, static uses slowest.
    #[test]
    fn bl1204_vrr_interval_matches_scene_within_refresh_range() {
        let range = VrrRange { min_hz: 48, max_hz: 144 };
        let mut clock = OutputClock::new_vrr(0, range);

        // Static scene → slowest interval (48 Hz).
        clock.set_scene(SceneCondition::Static);
        assert_eq!(clock.interval, range.slowest_interval(),
            "BL1204: static scene must use slowest VRR interval");

        // Continuous animation → fastest interval (144 Hz).
        clock.set_scene(SceneCondition::ContinuousAnimation);
        assert_eq!(clock.interval, range.fastest_interval(),
            "BL1204: continuous animation must use fastest VRR interval");

        // Fixed cadence 24 fps → interval clamped to range.
        clock.set_scene(SceneCondition::FixedCadence { fps: 24 });
        let ideal_24 = Duration::from_nanos(1_000_000_000 / 24);
        // 24 fps ideal (~41.67ms) is slower than 48 Hz slowest (~20.83ms),
        // so it should clamp to the slowest interval.
        assert_eq!(clock.interval, range.slowest_interval(),
            "BL1204: 24 fps fixed cadence must clamp to slowest VRR interval");
    }

    /// BL1204: frame_presented increments the counter, confirming the
    /// compositor tracks how many frames were successfully presented
    /// against the vsync schedule.
    #[test]
    fn bl1204_frame_presented_increments_counter() {
        let mut clock = OutputClock::new(0, 60);
        assert_eq!(clock.frames_presented, 0,
            "BL1204: initial frames_presented must be 0");

        clock.frame_presented();
        assert_eq!(clock.frames_presented, 1,
            "BL1204: frames_presented must be 1 after one presentation");

        clock.frame_presented();
        clock.frame_presented();
        assert_eq!(clock.frames_presented, 3,
            "BL1204: frames_presented must accumulate correctly");
    }

    // ---- BL1545: display link, frame-rate range, arbitration -------------------------------------------------------

    #[test]
    fn deadline_is_target_minus_render_time_minus_latency_budget_on_three_outputs() {
        let render = Duration::from_micros(4_000);
        let budget = Duration::from_micros(1_000);
        let any = FrameRateRange { min_hz: 24, max_hz: 144, preferred_hz: None };
        for hz in [30u32, 60, 120] {
            let link = DisplayLink::new(&any, hz, None);
            assert_eq!(link.granted_hz, hz, "a client that takes any rate gets the output's own");
            let interval = Duration::from_nanos(1_000_000_000 / hz as u64);
            let mut last_ts = Duration::ZERO;
            for n in 0..hz as u64 {
                let cb = link.callback(n);
                assert_eq!(cb.duration, interval);
                assert_eq!(cb.timestamp, interval * n as u32);
                assert_eq!(cb.target_presentation, cb.timestamp + interval);
                assert_eq!(cb.deadline(render, budget), cb.target_presentation - render - budget, "{hz} Hz frame {n}");
                assert!(n == 0 || cb.timestamp > last_ts, "one monotonic clock");
                last_ts = cb.timestamp;
            }
        }
        // a frame that cannot fit the budget has deadline zero, never a wrap-around
        let cb = DisplayLink::new(&any, 120, None).callback(0);
        assert_eq!(cb.deadline(Duration::from_millis(50), budget), Duration::ZERO);
    }

    #[test]
    fn a_24_to_60_client_on_a_120_hz_output_is_served_at_60() {
        let r = FrameRateRange { min_hz: 24, max_hz: 60, preferred_hz: None };
        assert_eq!(arbitrate(&r, 120, None), 60);
        assert_eq!(DisplayLink::new(&r, 120, None).granted_hz, 60);
        // on the other outputs of the family
        assert_eq!(arbitrate(&r, 60, None), 60);
        assert_eq!(arbitrate(&r, 30, None), 30, "a 30 Hz output serves what it has");
        // a preference inside the range wins among the achievable rates (120/5 = 24, 120/4 = 30)
        assert_eq!(arbitrate(&FrameRateRange { preferred_hz: Some(30), ..r }, 120, None), 30);
        assert_eq!(arbitrate(&FrameRateRange { preferred_hz: Some(25), ..r }, 120, None), 24);
        // a range the output cannot meet is not refused: it gets the output's rate
        assert_eq!(arbitrate(&FrameRateRange { min_hz: 100, max_hz: 144, preferred_hz: None }, 60, None), 60);
    }

    #[test]
    fn variable_refresh_serves_any_rate_in_its_range() {
        let vrr = Some(VrrRange { min_hz: 48, max_hz: 144 });
        let r = FrameRateRange { min_hz: 24, max_hz: 100, preferred_hz: Some(90) };
        assert_eq!(arbitrate(&r, 144, vrr), 90);
        assert_eq!(arbitrate(&FrameRateRange { preferred_hz: None, ..r }, 144, vrr), 100);
        // the client's range below the panel's minimum is lifted to the panel's minimum
        assert_eq!(arbitrate(&FrameRateRange { min_hz: 24, max_hz: 40, preferred_hz: None }, 144, vrr), 48);
    }
}
