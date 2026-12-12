//! OR5: Material tiers and missed-frame degradation.
//!
//! Per the Orbit design §8.2, materials have three quality tiers that degrade
//! gracefully under load rather than dropping frames:
//!
//! | Tier    | Behaviour                                              | When                              |
//! |---------|--------------------------------------------------------|-----------------------------------|
//! | Full    | Backdrop capture, full-resolution blur, noise, rim     | Default                           |
//! | Reduced | Downsampled backdrop, cheaper blur kernel, no noise    | Frame miss, low power             |
//! | Flat    | Opaque or translucent fill, no backdrop capture        | Thermal pressure, a11y, degraded  |
//!
//! Tier changes are per-material-instance and take effect on the next frame.
//! They are recorded so a user-visible change in appearance is explainable.
//!
//! The `FrameBudget` tracker monitors frame composition times and triggers
//! automatic tier downgrade when frames consistently exceed the target budget.
//! Recovery to higher tiers happens gradually after sustained good performance.

use std::time::{Duration, Instant};

/// Material quality tier per Orbit §8.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MaterialTier {
    /// Full quality: backdrop capture, full-resolution blur, noise, rim lighting.
    #[default]
    Full,
    /// Reduced quality: downsampled backdrop, cheaper blur kernel, no noise.
    Reduced,
    /// Flat fallback: opaque or translucent fill, no backdrop capture.
    Flat,
}

impl MaterialTier {
    /// Whether this tier performs backdrop capture (the most expensive operation).
    pub fn captures_backdrop(self) -> bool {
        matches!(self, Self::Full | Self::Reduced)
    }

    /// Whether this tier applies blur to the backdrop.
    pub fn blurs_backdrop(self) -> bool {
        matches!(self, Self::Full | Self::Reduced)
    }

    /// Whether this tier applies noise texture.
    pub fn has_noise(self) -> bool {
        matches!(self, Self::Full)
    }

    /// Whether this tier applies rim lighting.
    /// BL5323 (owner/pc4-glass-tier): Reduced keeps rim so glass never degrades
    /// below a frosted material with visible edge definition. Only Flat (which
    /// only activates when the user enables Reduce transparency) drops rim.
    pub fn has_rim(self) -> bool {
        matches!(self, Self::Full | Self::Reduced)
    }

    /// Blur radius scale factor relative to full quality.
    /// BL5323: Reduced keeps full blur radius (1.0) but uses a cheaper
    /// downsampled backdrop (downsample_factor=2) instead of halving the
    /// radius. This preserves the frosted-glass look while cutting cost.
    /// Flat = 0.0 (only when Reduce transparency is on).
    pub fn blur_scale(self) -> f32 {
        match self {
            Self::Full => 1.0,
            Self::Reduced => 1.0,
            Self::Flat => 0.0,
        }
    }

    /// Downsample factor for backdrop capture.
    /// Full = 1 (no downsample), Reduced = 2 (half resolution), Flat = N/A.
    pub fn downsample_factor(self) -> u32 {
        match self {
            Self::Full => 1,
            Self::Reduced => 2,
            Self::Flat => 1,
        }
    }

    /// 0 = Full ... 2 = Flat: larger is lower quality.
    pub fn rank(self) -> u8 {
        match self {
            Self::Full => 0,
            Self::Reduced => 1,
            Self::Flat => 2,
        }
    }

    /// Degrade one step toward lower quality. Already at Flat stays Flat.
    pub fn degrade(self) -> Self {
        match self {
            Self::Full => Self::Reduced,
            Self::Reduced => Self::Flat,
            Self::Flat => Self::Flat,
        }
    }

    /// Recover one step toward higher quality. Already at Full stays Full.
    pub fn recover(self) -> Self {
        match self {
            Self::Flat => Self::Reduced,
            Self::Reduced => Self::Full,
            Self::Full => Self::Full,
        }
    }

    /// Human-readable name for diagnostics and logging.
    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Reduced => "reduced",
            Self::Flat => "flat",
        }
    }
}

/// Reason for a tier change, recorded for diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TierChangeReason {
    /// Frame composition exceeded the budget threshold.
    MissedFrame,
    /// Low power mode activated.
    LowPower,
    /// Thermal pressure detected.
    ThermalPressure,
    /// Accessibility setting (reduce transparency).
    ReduceTransparency,
    /// GPU marked as degraded.
    GpuDegraded,
    /// Sustained good performance allows recovery.
    Recovery,
    /// Manual override (e.g., debug toggle).
    Manual,
}

impl TierChangeReason {
    pub fn label(self) -> &'static str {
        match self {
            Self::MissedFrame => "missed_frame",
            Self::LowPower => "low_power",
            Self::ThermalPressure => "thermal_pressure",
            Self::ReduceTransparency => "reduce_transparency",
            Self::GpuDegraded => "gpu_degraded",
            Self::Recovery => "recovery",
            Self::Manual => "manual",
        }
    }
}

/// A recorded tier change event for diagnostics.
#[derive(Debug, Clone)]
pub struct TierChangeEvent {
    pub from: MaterialTier,
    pub to: MaterialTier,
    pub reason: TierChangeReason,
    pub at: Instant,
    pub frame_time_ms: f64,
}

/// Default target frame budget: 16.67ms for 60 Hz display.
const DEFAULT_TARGET_FRAME_MS: f64 = 16.67;

/// Default threshold above which a frame is considered "missed" (1.5× target).
const DEFAULT_MISS_THRESHOLD_MS: f64 = DEFAULT_TARGET_FRAME_MS * 1.5;

/// BL1717: how long after the compositor starts its frames are not counted against the material budget. The first frames of a
/// session are slow for reasons that are not the glass (shader and pipeline compilation, the first paint of every shell surface,
/// icon and font loading): a VM boot log shows 75 ms and 93 ms frames, and the tier Full -> Reduced -> Flat inside the first
/// second, every surface then drawn as an opaque fill. Sustained misses after this window still degrade as before.
pub const STARTUP_GRACE: Duration = Duration::from_secs(5);

/// BL1717: a tier below Full climbs one step after this long with no missed deadline. Idle time counts: a static desktop
/// presents no frames, so frame counting alone would leave a startup spike's Flat tier in place for good.
pub const IDLE_RECOVERY: Duration = Duration::from_secs(3);

/// What renders the frames: decides how far missed frames alone may degrade the materials.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuClass {
    /// A real GPU: a missed frame is a spike, never a reason for opaque surfaces (floor Reduced).
    Hardware,
    /// The compositor's own CPU composition or a software GL: slow by nature, so sustained misses may go all the way to Flat.
    Software,
}

/// The raster time a frame may take before it counts as missed, in the budget's target milliseconds (the miss threshold is 1.5x
/// this): the Orbit raster phase budget of 10 ms at 60 Hz for a GPU (scaled with the refresh rate), and the whole frame interval
/// for the compositor's own CPU composition, which cannot be held to a GPU's phase budget.
pub fn raster_budget_ms(class: GpuClass, refresh_hz: u32) -> f64 {
    let hz = if refresh_hz > 0 { refresh_hz as f64 } else { 60.0 };
    match class {
        GpuClass::Hardware => 10.0 * (60.0 / hz),
        GpuClass::Software => 1000.0 / hz,
    }
}

/// BL1861: what a frame cost, on the right clock. The wall time around `gpu_frame` includes whatever the frame waits for: with direct
/// scan-out the render into the scan-out buffer finishes only once the display has let go of it, so the figure comes out as one
/// vblank (16.7 ms), two (33.3 ms) or any multiple (the test machine's RTX 2060 session log: frame_ms 15.6, 16.0, 17.3 and then 33.3 and 35.6 for the
/// frames that took the tier to Reduced). The GL timer queries of the render path measure the frame's own work, GPU and CPU
/// (`gpu::rastertime`): that is the budget's input whenever they answer; the wall time is the fallback for a path without them
/// (the compositor's CPU composition, where raster is the work).
pub fn frame_costs(layer_times: &[crate::gpu::rastertime::Sample], wall_raster_us: u64, presented: bool) -> Vec<Duration> {
    if !layer_times.is_empty() {
        return layer_times.iter().map(|s| Duration::from_secs_f64(s.iter().sum::<f64>().max(0.0) / 1000.0)).collect();
    }
    if presented && wall_raster_us > 0 {
        return vec![Duration::from_micros(wall_raster_us)];
    }
    Vec::new()
}

/// Feeds a [`FrameBudget`]: ignores the startup window, enforces the GPU class's floor and promotes the tier back after idle
/// time with no missed deadlines.
#[derive(Debug, Clone, Copy)]
pub struct TierSupervisor {
    started: Instant,
    grace: Duration,
    /// the last moment a deadline was missed (or the tier changed): the idle-recovery clock starts here
    quiet_since: Instant,
}

impl TierSupervisor {
    pub fn new(started: Instant, grace: Duration, class: GpuClass, budget: &mut FrameBudget) -> Self {
        // BL5603: missed frames alone never take the blur away, on any renderer: Reduced (a downsampled frosted glass with its rim) is the floor.
        // Flat comes only from Reduce transparency, thermal pressure or safe mode.
        let _ = class;
        budget.set_miss_floor(MaterialTier::Reduced);
        Self { started, grace, quiet_since: started }
    }

    /// True once `now` is past the grace window.
    pub fn open(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) >= self.grace
    }

    /// Record a presented frame's raster time at `now`: inside the grace window it is ignored (the tier cannot change).
    pub fn record(&mut self, budget: &mut FrameBudget, took: Duration, now: Instant) -> (MaterialTier, bool) {
        if !self.open(now) {
            return (budget.tier(), false);
        }
        let before = budget.consecutive_misses();
        let out = budget.record_frame(took);
        if budget.consecutive_misses() > before || out.1 {
            self.quiet_since = now;
        }
        out
    }

    /// Call on every pass of the main loop, frames or not: after [`IDLE_RECOVERY`] with no missed deadline the tier climbs a step
    /// (and the clock restarts, so Flat -> Reduced -> Full takes two such stretches).
    pub fn tick(&mut self, budget: &mut FrameBudget, now: Instant) -> (MaterialTier, bool) {
        if !self.open(now) || now.saturating_duration_since(self.quiet_since) < IDLE_RECOVERY {
            return (budget.tier(), false);
        }
        let out = budget.recover_after_idle();
        if out.1 {
            self.quiet_since = now;
        }
        out
    }
}

/// Number of consecutive missed frames before triggering degradation. BL5603 (owner, the test laptop): was 3, so on a laptop whose frames took
/// 30-290 ms the tier fell Full -> Reduced inside a quarter of a second, again and again (the session log shows it flip every few seconds
/// while a person was just using the desktop). A drop now needs a SUSTAINED stretch of misses: this many in a row, adding up to
/// `SUSTAINED_MISS_MS` of missed frame time.
pub const CONSECUTIVE_MISS_THRESHOLD: u32 = 30;

/// BL5603: the missed frame time (summed over the consecutive misses) that has to pile up before the tier drops one step.
pub const SUSTAINED_MISS_MS: f64 = 2000.0;

/// Number of consecutive good frames before allowing recovery.
const RECOVERY_THRESHOLD: u32 = 60;

/// Maximum number of tier change events to retain for diagnostics.
const MAX_EVENTS: usize = 64;

/// Tracks frame composition times and manages automatic material tier
/// degradation and recovery per Orbit §6.4 and §8.2.
pub struct FrameBudget {
    /// Current active tier.
    tier: MaterialTier,
    /// Consecutive frames exceeding the miss threshold.
    consecutive_misses: u32,
    /// BL5603: the frame time those consecutive misses add up to (ms).
    miss_ms: f64,
    /// Consecutive frames within budget (for recovery).
    consecutive_good: u32,
    /// Rolling window of recent frame times for diagnostics.
    frame_times: Vec<f64>,
    /// Maximum size of the rolling window.
    max_frame_times: usize,
    /// Recorded tier change events.
    events: Vec<TierChangeEvent>,
    /// Whether accessibility reduce-transparency forces flat tier.
    reduce_transparency: bool,
    /// Whether low power mode is active.
    low_power: bool,
    /// Target frame budget in milliseconds; miss threshold is 1.5× this value.
    /// Defaults to 16.67 ms (60 Hz) when constructed with `new()`.
    target_frame_ms: f64,
    /// BL1717: the lowest tier missed frames alone may reach. A real GPU never falls to Flat on frame time (its misses are a
    /// passing spike); Flat there comes only from accessibility, thermal pressure or safe mode.
    miss_floor: MaterialTier,
}

impl Default for FrameBudget {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameBudget {
    pub fn new() -> Self {
        Self {
            tier: MaterialTier::Full,
            consecutive_misses: 0,
            miss_ms: 0.0,
            consecutive_good: 0,
            frame_times: Vec::with_capacity(120),
            max_frame_times: 120,
            events: Vec::with_capacity(MAX_EVENTS),
            reduce_transparency: false,
            low_power: false,
            target_frame_ms: DEFAULT_TARGET_FRAME_MS,
            // BL5323 (owner/pc4-glass-tier): missed frames alone never drop
            // below Reduced (frosted glass with rim). Flat is reserved for
            // Reduce transparency, thermal pressure or safe mode only.
            miss_floor: MaterialTier::Reduced,
        }
    }

    /// Create a `FrameBudget` with a specific target frame budget in milliseconds.
    /// The miss threshold is set to 1.5× this value so tier degradation triggers
    /// when raster consistently exceeds the actual display budget (e.g. 10 ms at
    /// 60 Hz for OR20) rather than only at the default 25 ms.
    pub fn with_target_frame_ms(target_ms: f64) -> Self {
        let mut fb = Self::new();
        fb.target_frame_ms = if target_ms > 0.0 {
            target_ms
        } else {
            DEFAULT_TARGET_FRAME_MS
        };
        fb
    }

    /// The miss threshold in milliseconds: 1.5× the target frame budget.
    fn miss_threshold_ms(&self) -> f64 {
        self.target_frame_ms * 1.5
    }

    /// Consecutive missed frames so far.
    pub fn consecutive_misses(&self) -> u32 {
        self.consecutive_misses
    }

    /// Current active material tier.
    pub fn tier(&self) -> MaterialTier {
        self.tier
    }

    /// Record a frame's composition time and potentially adjust the tier.
    /// Returns the (possibly changed) tier and whether it changed this frame.
    pub fn record_frame(&mut self, took: Duration) -> (MaterialTier, bool) {
        let ms = took.as_secs_f64() * 1000.0;
        self.push_frame_time(ms);

        let old_tier = self.tier;

        // Accessibility override always wins.
        if self.reduce_transparency {
            if self.tier != MaterialTier::Flat {
                self.set_tier(MaterialTier::Flat, TierChangeReason::ReduceTransparency, ms);
            }
            return (self.tier, self.tier != old_tier);
        }

        // Low power caps at Reduced.
        if self.low_power && self.tier == MaterialTier::Full {
            self.set_tier(MaterialTier::Reduced, TierChangeReason::LowPower, ms);
            return (self.tier, true);
        }

        let miss_ms = self.miss_threshold_ms();
        if ms > miss_ms {
            self.consecutive_misses += 1;
            self.miss_ms += ms;
            self.consecutive_good = 0;

            // BL5603: sustained misses only: enough of them in a row AND enough missed time (one slow frame, or a burst, never drops the tier)
            if self.consecutive_misses >= CONSECUTIVE_MISS_THRESHOLD && self.miss_ms >= SUSTAINED_MISS_MS {
                let new_tier = self.tier.degrade();
                if new_tier != self.tier && new_tier.rank() <= self.miss_floor.rank() {
                    self.set_tier(new_tier, TierChangeReason::MissedFrame, ms);
                    self.consecutive_misses = 0;
                    self.miss_ms = 0.0;
                }
            }
        } else {
            self.consecutive_good += 1;
            self.consecutive_misses = 0;
            self.miss_ms = 0.0;

            // Only recover if not constrained by low power.
            if self.consecutive_good >= RECOVERY_THRESHOLD && !self.low_power {
                let new_tier = self.tier.recover();
                if new_tier != self.tier {
                    self.set_tier(new_tier, TierChangeReason::Recovery, ms);
                    self.consecutive_good = 0;
                }
            }
        }

        (self.tier, self.tier != old_tier)
    }

    /// BL1717: set the lowest tier that missed frames alone may reach (`Flat` by default). A real GPU uses `Reduced`.
    pub fn set_miss_floor(&mut self, floor: MaterialTier) {
        self.miss_floor = floor;
        // a tier already below the new floor that missed frames put it there climbs back at once
        if self.tier.rank() > floor.rank() && !self.reduce_transparency {
            self.set_tier(floor, TierChangeReason::Recovery, 0.0);
        }
    }

    /// BL1717: promote one step after a stretch with no missed deadline. A static desktop presents no frames, so the "60
    /// consecutive good frames" rule never fires there; idle time is healthy time. Accessibility (Flat forced by
    /// reduce-transparency) and the low-power cap are respected. Returns the (possibly changed) tier and whether it changed.
    pub fn recover_after_idle(&mut self) -> (MaterialTier, bool) {
        if self.reduce_transparency || self.tier == MaterialTier::Full {
            return (self.tier, false);
        }
        let next = self.tier.recover();
        if self.low_power && next == MaterialTier::Full {
            return (self.tier, false);
        }
        self.set_tier(next, TierChangeReason::Recovery, 0.0);
        self.consecutive_misses = 0;
        self.miss_ms = 0.0;
        self.consecutive_good = 0;
        (self.tier, true)
    }

    /// Set the reduce-transparency accessibility flag. Forces flat tier when true.
    pub fn set_reduce_transparency(&mut self, enabled: bool) {
        self.reduce_transparency = enabled;
        if enabled && self.tier != MaterialTier::Flat {
            self.set_tier(
                MaterialTier::Flat,
                TierChangeReason::ReduceTransparency,
                0.0,
            );
        } else if !enabled && self.tier == MaterialTier::Flat {
            // Recover to Reduced first, not directly to Full.
            self.set_tier(MaterialTier::Reduced, TierChangeReason::Recovery, 0.0);
        }
    }

    /// Set low power mode. Caps tier at Reduced when active.
    pub fn set_low_power(&mut self, enabled: bool) {
        self.low_power = enabled;
        if enabled && self.tier == MaterialTier::Full {
            self.set_tier(MaterialTier::Reduced, TierChangeReason::LowPower, 0.0);
        }
    }

    /// Force a specific tier (for manual override or testing).
    pub fn force_tier(&mut self, tier: MaterialTier, reason: TierChangeReason) {
        self.set_tier(tier, reason, 0.0);
        self.consecutive_misses = 0;
        self.consecutive_good = 0;
    }

    /// Recent tier change events for diagnostics (most recent last).
    pub fn events(&self) -> &[TierChangeEvent] {
        &self.events
    }

    /// Recent frame times in milliseconds (most recent last).
    pub fn frame_times(&self) -> &[f64] {
        &self.frame_times
    }

    /// Statistics over recent frame times.
    pub fn stats(&self) -> FrameStats {
        let ft = &self.frame_times;
        if ft.is_empty() {
            return FrameStats {
                count: 0,
                min: 0.0,
                max: 0.0,
                avg: 0.0,
                p95: 0.0,
                missed: 0,
            };
        }
        let mut sorted = ft.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let sum: f64 = sorted.iter().sum();
        let p95_idx = ((sorted.len() as f64 * 0.95).ceil() as usize).clamp(1, sorted.len()) - 1;
        FrameStats {
            count: ft.len(),
            min: sorted[0],
            max: *sorted.last().unwrap(),
            avg: sum / ft.len() as f64,
            p95: sorted[p95_idx],
            missed: ft.iter().filter(|&&t| t > self.miss_threshold_ms()).count(),
        }
    }

    fn set_tier(&mut self, tier: MaterialTier, reason: TierChangeReason, frame_time_ms: f64) {
        if tier == self.tier {
            return;
        }
        let event = TierChangeEvent {
            from: self.tier,
            to: tier,
            reason,
            at: Instant::now(),
            frame_time_ms,
        };
        tracing::info!(
            from = self.tier.label(),
            to = tier.label(),
            reason = reason.label(),
            frame_ms = frame_time_ms,
            "OR5: material tier changed"
        );
        self.tier = tier;
        // BL3799: propagate the tier change to the glass rendering thread-local
        // so material_blur scales the radius and add_backdrop_noise suppresses
        // grain when degraded to Reduced or Flat.
        super::glass::set_current_tier(tier);
        if self.events.len() >= MAX_EVENTS {
            self.events.remove(0);
        }
        self.events.push(event);
    }

    fn push_frame_time(&mut self, ms: f64) {
        if self.frame_times.len() >= self.max_frame_times {
            self.frame_times.remove(0);
        }
        self.frame_times.push(ms);
    }
}

/// Summary statistics over recent frame times.
#[derive(Debug, Clone)]
pub struct FrameStats {
    pub count: usize,
    pub min: f64,
    pub max: f64,
    pub avg: f64,
    pub p95: f64,
    pub missed: usize,
}

// ---------------------------------------------------------------------------
// Missed-frame accounting and declared degradation (fluid.md section 8 rule 4 and section 20, BL1546)
// ---------------------------------------------------------------------------

/// Why a frame missed, attributed in the `FrameMissed` record (the same causes as the frame clock's `tempo::MissCause`, kept
/// here because this module is also built into the binary, which has no `tempo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissCause {
    RasterOverrun,
    LateClientFence,
    PresentMissed,
    GpuStall,
}

/// What a frame gives up when it misses, in the declared order: the drop shadow first, then blur, then animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Degradation {
    DropShadow,
    DropBlur,
    DropAnimation,
}

impl Degradation {
    /// The declared order, cheapest loss first.
    pub const ORDER: [Degradation; 3] = [Degradation::DropShadow, Degradation::DropBlur, Degradation::DropAnimation];
}

/// The `FrameMissed` telemetry record of Appendix D: display, client, deadline, cause.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameMissed {
    pub display: usize,
    pub client: String,
    /// the deadline that was missed, ms on the display clock
    pub deadline_ms: f64,
    /// how long the frame actually took, ms
    pub took_ms: f64,
    pub cause: MissCause,
}

/// What the compositor did with one submitted frame.
#[derive(Debug, Clone, PartialEq)]
pub enum FrameOutcome {
    /// presented on time with everything still on (or still degraded from earlier misses)
    OnTime,
    /// presented late: the miss was recorded and `step` is the newly dropped feature, when one was left to drop
    Missed { step: Option<Degradation> },
    /// no target presentation timestamp: the frame is held for the next tick, never presented without one (no tearing)
    Deferred,
}

/// Consecutive on-time frames before one degradation step is given back.
const RESTORE_AFTER_GOOD_FRAMES: u32 = 60;

/// Per-display ledger of misses and the declared degradation state of a frame.
#[derive(Debug, Default)]
pub struct MissLedger {
    dropped: Vec<Degradation>,
    misses: Vec<FrameMissed>,
    deferred: u64,
    presented: u64,
    good_run: u32,
}

impl MissLedger {
    pub fn new() -> Self {
        Self::default()
    }

    /// Submit a frame for `client` on `display` that took `took` against a `deadline`; `target_known` is false when the
    /// server has no target presentation timestamp for it.
    pub fn submit(
        &mut self,
        display: usize,
        client: &str,
        took: Duration,
        deadline: Duration,
        target_known: bool,
        cause: MissCause,
    ) -> FrameOutcome {
        if !target_known {
            self.deferred += 1;
            return FrameOutcome::Deferred;
        }
        self.presented += 1;
        if took <= deadline {
            self.good_run += 1;
            if self.good_run >= RESTORE_AFTER_GOOD_FRAMES {
                self.dropped.pop();
                self.good_run = 0;
            }
            return FrameOutcome::OnTime;
        }
        self.good_run = 0;
        self.misses.push(FrameMissed {
            display,
            client: client.to_string(),
            deadline_ms: deadline.as_secs_f64() * 1000.0,
            took_ms: took.as_secs_f64() * 1000.0,
            cause,
        });
        let step = Degradation::ORDER.iter().copied().find(|d| !self.dropped.contains(d));
        if let Some(d) = step {
            self.dropped.push(d);
        }
        FrameOutcome::Missed { step }
    }

    /// Whether `d` is currently dropped from the frame.
    pub fn is_dropped(&self, d: Degradation) -> bool {
        self.dropped.contains(&d)
    }

    /// The attributed miss records, oldest first.
    pub fn misses(&self) -> &[FrameMissed] {
        &self.misses
    }

    /// Misses attributed to one client.
    pub fn misses_for(&self, client: &str) -> usize {
        self.misses.iter().filter(|m| m.client == client).count()
    }

    pub fn deferred(&self) -> u64 {
        self.deferred
    }

    pub fn presented(&self) -> u64 {
        self.presented
    }
}

// ---------------------------------------------------------------------------
// Material degradation and the opaque approximation (fluid.md section 20 "Thermal pressure", section 15, Appendix C, BL1549)
// ---------------------------------------------------------------------------

use super::material_tokens::{self, MaterialToken};

/// The display's thermal stage as the compositor reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ThermalStage {
    Nominal,
    /// first step: cost class 4 materials give up a class
    Throttled,
    /// second step: cost class 4 materials become opaque
    Critical,
}

/// What a material resolves to for rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedMaterial {
    /// rendered as a glass material at this cost class
    Class(u8),
    /// its opaque approximation
    Opaque,
}

/// The `MaterialDegraded` telemetry record of Appendix D: surface, from, to, reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialDegraded {
    pub surface: u64,
    pub from: ResolvedMaterial,
    pub to: ResolvedMaterial,
    pub reason: TierChangeReason,
}

/// Resolves every registered surface's material under thermal pressure and Reduce transparency, and records each change.
#[derive(Debug, Default)]
pub struct MaterialGovernor {
    surfaces: Vec<(u64, &'static MaterialToken, ResolvedMaterial)>,
    thermal: Option<ThermalStage>,
    reduce_transparency: bool,
    events: Vec<MaterialDegraded>,
}

impl MaterialGovernor {
    pub fn new() -> Self {
        Self::default()
    }

    fn target(&self, t: &MaterialToken) -> ResolvedMaterial {
        if self.reduce_transparency {
            return ResolvedMaterial::Opaque;
        }
        // BL5323 (owner/pc4-glass-tier): thermal degradation never drops below
        // Class(2) — the lowest frosted material class with blur. Opaque is
        // reserved for Reduce transparency only. This ensures glass always
        // retains visible frost and rim even under thermal pressure.
        match (t.cost_class, self.thermal.unwrap_or(ThermalStage::Nominal)) {
            (4, ThermalStage::Throttled) => ResolvedMaterial::Class(3),
            (4, ThermalStage::Critical) => ResolvedMaterial::Class(2),
            (c, _) => ResolvedMaterial::Class(c),
        }
    }

    /// Register a surface with its Appendix C material (class 4 surfaces must have declared themselves; see
    /// `material_tokens::create_surface`).
    pub fn register(&mut self, surface: u64, material: &str) -> Result<(), material_tokens::MaterialError> {
        let s = material_tokens::create_surface(material, true)?;
        let at = self.target(s.material);
        self.surfaces.push((surface, s.material, at));
        Ok(())
    }

    fn reconcile(&mut self, reason: TierChangeReason) {
        let (thermal, reduce) = (self.thermal, self.reduce_transparency);
        let probe = MaterialGovernor { thermal, reduce_transparency: reduce, ..MaterialGovernor::default() };
        for (id, tok, cur) in &mut self.surfaces {
            let to = probe.target(tok);
            if to != *cur {
                self.events.push(MaterialDegraded { surface: *id, from: *cur, to, reason });
                *cur = to;
            }
        }
    }

    pub fn set_thermal(&mut self, stage: ThermalStage) {
        self.thermal = Some(stage);
        self.reconcile(TierChangeReason::ThermalPressure);
    }

    pub fn set_reduce_transparency(&mut self, on: bool) {
        self.reduce_transparency = on;
        self.reconcile(TierChangeReason::ReduceTransparency);
    }

    pub fn resolved(&self, surface: u64) -> Option<ResolvedMaterial> {
        self.surfaces.iter().find(|s| s.0 == surface).map(|s| s.2)
    }

    pub fn events(&self) -> &[MaterialDegraded] {
        &self.events
    }
}

/// The opaque approximation of a material: one authored colour pair, dark and light. The roles are the current theme's;
/// the exact assignment is `design spec (pending)`, so this introduces no colour of its own: each material takes the
/// theme role its glass tints with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpaquePair {
    pub dark: [u8; 3],
    pub light: [u8; 3],
}

fn theme_role(mode: &str, role: &str) -> [u8; 3] {
    let hex = sankasi_ui::theme::tokens()["color"][mode][role].as_str().unwrap_or("#000000").trim_start_matches('#').to_string();
    let v = u32::from_str_radix(&hex, 16).unwrap_or(0);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// The theme role of each material's opaque approximation (design spec (pending): the current tint roles).
fn opaque_role(material: &str) -> Option<&'static str> {
    Some(match material {
        "chrome" | "rail" | "under" => "side",
        "sidebar" | "contentBackground" => "panel",
        // BL5178 (loop47/material-rims-shadows): card material uses the raised
        // role so its opaque fallback under Reduce transparency matches the
        // frosted card's tint colour rather than falling through to sidebar.
        "card" => "raised",
        "menu" | "popover" | "tooltip" | "hud" => "overlay",
        "sheet" | "glass" => "raised",
        "windowBackground" | "fullscreenOverlay" => "bg",
        "selection" => "hover",
        _ => return None,
    })
}

/// The opaque colour pair of an Appendix C material.
pub fn opaque_pair(material: &str) -> Option<OpaquePair> {
    let role = opaque_role(material)?;
    Some(OpaquePair { dark: theme_role("dark", role), light: theme_role("light", role) })
}

/// WCAG relative luminance of an sRGB colour.
pub fn relative_luminance(c: [u8; 3]) -> f64 {
    let f = |v: u8| {
        let s = v as f64 / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

/// WCAG contrast ratio of two colours.
pub fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod bl1861_frame_cost_tests {
    use super::*;
    use crate::gpu::rastertime::{Sample, LAYERS};

    fn sample(total_ms: f64) -> Sample {
        let mut s = [0.0; LAYERS.len()];
        s[0] = total_ms * 0.5;
        s[3] = total_ms * 0.5;
        s
    }

    #[test]
    fn the_timer_queries_are_the_frame_cost_and_the_wall_time_only_a_fallback() {
        let costs = frame_costs(&[sample(2.0), sample(3.5)], 33_000, true);
        assert_eq!(costs.len(), 2, "one cost per measured frame, however slow the wall time was");
        assert!((costs[0].as_secs_f64() * 1000.0 - 2.0).abs() < 1e-9 && (costs[1].as_secs_f64() * 1000.0 - 3.5).abs() < 1e-9);
        // no queries: the wall raster time stands in, once per presented frame
        assert_eq!(frame_costs(&[], 12_000, true), vec![Duration::from_micros(12_000)]);
        assert!(frame_costs(&[], 12_000, false).is_empty(), "no frame presented, nothing to judge");
        assert!(frame_costs(&[], 0, true).is_empty());
    }

    /// the test machine (RTX 2060, direct scan-out, 28 Nov): wall times of one and two vblanks (16.0 .. 17.3 and 33.3 .. 35.6 ms) took the tier to
    /// Reduced over and over while the GPU's own work was a couple of milliseconds. Judged on the timer queries the tier never leaves Full.
    #[test]
    fn vblank_multiples_in_the_wall_time_do_not_move_the_tier_when_the_gpu_work_is_small() {
        let t0 = Instant::now();
        let mut b = FrameBudget::with_target_frame_ms(raster_budget_ms(GpuClass::Hardware, 60));
        let mut sup = TierSupervisor::new(t0, Duration::ZERO, GpuClass::Hardware, &mut b);
        let walls_us = [16_000u64, 17_303, 16_298, 33_315, 35_597, 15_561, 33_000, 16_010];
        for (n, wall) in walls_us.iter().cycle().take(400).enumerate() {
            for cost in frame_costs(&[sample(1.5 + (n % 4) as f64)], *wall, true) {
                sup.record(&mut b, cost, t0 + Duration::from_millis(17 * n as u64));
            }
        }
        assert_eq!(b.tier(), MaterialTier::Full);
        assert!(b.events().is_empty());
        // the same walls fed as raster time (the old clock) did leave Full
        let mut old = FrameBudget::with_target_frame_ms(raster_budget_ms(GpuClass::Hardware, 60));
        // BL5603: a drop needs a sustained stretch now (30 misses in a row adding up to 2 s), so the old clock is fed enough of them
        for wall in walls_us.iter().cycle().take(400) {
            old.record_frame(Duration::from_micros(*wall));
        }
        assert_ne!(old.tier(), MaterialTier::Full, "the wall clock is what degraded the test machine");
    }

    /// A frame whose own GPU work really is over budget still degrades.
    #[test]
    fn real_gpu_work_over_the_budget_still_degrades() {
        let t0 = Instant::now();
        let mut b = FrameBudget::with_target_frame_ms(raster_budget_ms(GpuClass::Hardware, 60));
        let mut sup = TierSupervisor::new(t0, Duration::ZERO, GpuClass::Hardware, &mut b);
        // BL5603: sustained misses: 22 ms of real GPU work, 110 frames in a row (2.4 s)
        for n in 0..110u64 {
            for cost in frame_costs(&[sample(22.0)], 24_000, true) {
                sup.record(&mut b, cost, t0 + Duration::from_millis(17 * n));
            }
        }
        assert_eq!(b.tier(), MaterialTier::Reduced);
    }
}

#[cfg(test)]
mod bl1717_startup_gate_tests {
    use super::*;

    fn budget() -> FrameBudget {
        FrameBudget::with_target_frame_ms(10.0)
    }
    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// The VM boot log of BL1717: frames of 75 and 93 ms inside the first second took the tier to Flat (every material opaque).
    /// Inside the grace window the same frames change nothing; the same misses after it still degrade a software renderer.
    #[test]
    fn slow_startup_frames_do_not_turn_the_glass_opaque_but_sustained_misses_still_degrade() {
        let t0 = Instant::now();
        let mut b = budget();
        let mut sup = TierSupervisor::new(t0, STARTUP_GRACE, GpuClass::Software, &mut b);
        for i in 0..40 {
            let (tier, changed) = sup.record(&mut b, ms(if i % 2 == 0 { 75 } else { 93 }), t0 + ms(25 * i));
            assert_eq!(tier, MaterialTier::Full);
            assert!(!changed);
        }
        assert!(b.events().is_empty(), "nothing was recorded during the grace window");
        let after = t0 + STARTUP_GRACE + Duration::from_secs(1);
        let mut tier = MaterialTier::Full;
        // BL5603: sustained misses (30 in a row, 2.4 s of them) degrade one step, and never to Flat: the blur stays on every renderer
        for i in 0..30 {
            tier = sup.record(&mut b, ms(80), after + ms(16 * i)).0;
        }
        assert_eq!(tier, MaterialTier::Reduced, "a sustained stretch after the grace window still degrades a software renderer, to Reduced");
    }

    /// The row's scenario: a slow first second, then an idle desktop (no frames at all). The tier must come back to Full.
    #[test]
    fn a_slow_first_second_then_an_idle_desktop_returns_to_full() {
        let t0 = Instant::now();
        let mut b = budget();
        let mut sup = TierSupervisor::new(t0, Duration::ZERO, GpuClass::Software, &mut b); // no grace: the worst case
        for i in 0..30 {
            sup.record(&mut b, ms(90), t0 + ms(100 * i));
        }
        // BL5603: the spike is sustained here (30 misses, 2.7 s) and takes the tier to Reduced, never to Flat
        assert_eq!(b.tier(), MaterialTier::Reduced, "the startup spike took the tier to Reduced");
        // an idle desktop presents nothing; only the loop's ticks run
        let mut now = t0 + Duration::from_secs(4);
        let mut seen = vec![b.tier()];
        for _ in 0..40 {
            now += ms(500);
            let (tier, changed) = sup.tick(&mut b, now);
            if changed {
                seen.push(tier);
            }
        }
        assert_eq!(seen, [MaterialTier::Reduced, MaterialTier::Full], "one step per quiet stretch");
        assert_eq!(b.tier(), MaterialTier::Full);
        assert_eq!(b.events().last().unwrap().reason, TierChangeReason::Recovery);
    }

    /// A deadline missed during a quiet stretch restarts the idle clock, so the tier does not climb while frames are still slow.
    #[test]
    fn a_missed_deadline_restarts_the_idle_clock() {
        let t0 = Instant::now();
        let mut b = budget();
        let mut sup = TierSupervisor::new(t0, Duration::ZERO, GpuClass::Software, &mut b);
        b.force_tier(MaterialTier::Reduced, TierChangeReason::MissedFrame);
        sup.record(&mut b, ms(40), t0 + ms(2900)); // a miss just before the stretch would end
        assert_eq!(sup.tick(&mut b, t0 + ms(3100)), (MaterialTier::Reduced, false));
        assert_eq!(sup.tick(&mut b, t0 + ms(2900) + IDLE_RECOVERY).0, MaterialTier::Full);
    }

    /// A real GPU never sits in Flat because of frame time: missed frames stop at Reduced (the test machine: an RTX 2060 on the readback path, 16-23 ms).
    /// the test machine (28 Nov) frames of 12-16 ms flapped the tier Reduced <-> Flat against a 15 ms threshold. On the CPU path's budget (the
    /// frame interval) the same frames are healthy and the tier never moves; a GPU-class renderer with the same frames (the test machine's
    /// readback path) is held at Reduced by its floor, never Flat (next test).
    #[test]
    fn frames_of_12_to_16_ms_are_not_missed_deadlines_on_the_cpu_path() {
        let t0 = Instant::now();
        let mut b = FrameBudget::with_target_frame_ms(raster_budget_ms(GpuClass::Software, 60));
        let mut sup = TierSupervisor::new(t0, Duration::ZERO, GpuClass::Software, &mut b);
        for i in 0..600u64 {
            let took = [12.2, 12.3, 15.7, 16.1, 16.2][(i % 5) as usize];
            sup.record(&mut b, Duration::from_secs_f64(took / 1000.0), t0 + ms(17 * i));
        }
        assert_eq!(b.tier(), MaterialTier::Full);
        assert!(b.events().is_empty());
        // the GPU's phase budget would have called the same frames missed
        let mut g = FrameBudget::with_target_frame_ms(raster_budget_ms(GpuClass::Hardware, 60));
        // BL5603: sustained: 130 frames in a row (2 s of misses)
        for _ in 0..130 {
            g.record_frame(Duration::from_millis(16));
        }
        assert_ne!(g.tier(), MaterialTier::Full);
    }

    #[test]
    fn the_raster_budget_follows_the_renderer_and_the_refresh_rate() {
        assert_eq!(raster_budget_ms(GpuClass::Hardware, 60), 10.0);
        assert_eq!(raster_budget_ms(GpuClass::Hardware, 120), 5.0);
        assert!((raster_budget_ms(GpuClass::Software, 60) - 16.6667).abs() < 0.01);
        assert_eq!(raster_budget_ms(GpuClass::Software, 0), 1000.0 / 60.0);
    }

    #[test]
    fn a_hardware_gpu_never_falls_to_flat_on_missed_frames() {
        let t0 = Instant::now();
        let mut b = budget();
        let mut sup = TierSupervisor::new(t0, Duration::ZERO, GpuClass::Hardware, &mut b);
        for i in 0..200 {
            sup.record(&mut b, ms(90), t0 + ms(20 * i));
        }
        assert_eq!(b.tier(), MaterialTier::Reduced);
    }

    /// the test machine's session: an RTX 2060 whose display import fell back to a readback path, frames of 16-23 ms against the GPU's 15 ms miss
    /// threshold, with idle stretches between bursts. Ten simulated minutes: the tier is never Flat (the glass is never opaque).
    #[test]
    fn pc3_readback_frames_with_idle_gaps_never_reach_flat() {
        let t0 = Instant::now();
        let mut b = FrameBudget::with_target_frame_ms(raster_budget_ms(GpuClass::Hardware, 60));
        let mut sup = TierSupervisor::new(t0, STARTUP_GRACE, GpuClass::Hardware, &mut b);
        let mut now = t0;
        for burst in 0..60u64 {
            for i in 0..90u64 {
                now = t0 + Duration::from_secs(10 * burst) + ms(17 * i);
                sup.record(&mut b, ms(16 + (i % 8)), now);
                assert_ne!(b.tier(), MaterialTier::Flat, "burst {burst} frame {i}");
            }
            for s in 2..10u64 {
                sup.tick(&mut b, t0 + Duration::from_secs(10 * burst + s));
                assert_ne!(b.tier(), MaterialTier::Flat);
            }
        }
        let _ = now;
    }

    /// Reduce transparency (an accessibility request) is not undone by idle time.
    #[test]
    fn idle_time_does_not_undo_reduce_transparency() {
        let t0 = Instant::now();
        let mut b = budget();
        let mut sup = TierSupervisor::new(t0, Duration::ZERO, GpuClass::Software, &mut b);
        b.set_reduce_transparency(true);
        assert_eq!(sup.tick(&mut b, t0 + Duration::from_secs(60)), (MaterialTier::Flat, false));
    }

    #[test]
    fn the_grace_window_ends_exactly_when_stated() {
        let t0 = Instant::now();
        let mut b = budget();
        let sup = TierSupervisor::new(t0, Duration::from_secs(5), GpuClass::Software, &mut b);
        assert!(!sup.open(t0 + ms(4999)));
        assert!(sup.open(t0 + Duration::from_secs(5)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn or5_default_tier_is_full() {
        let fb = FrameBudget::new();
        assert_eq!(fb.tier(), MaterialTier::Full);
    }

    #[test]
    fn or5_tier_properties() {
        assert!(MaterialTier::Full.captures_backdrop());
        assert!(MaterialTier::Full.blurs_backdrop());
        assert!(MaterialTier::Full.has_noise());
        assert!(MaterialTier::Full.has_rim());
        assert_eq!(MaterialTier::Full.blur_scale(), 1.0);
        assert_eq!(MaterialTier::Full.downsample_factor(), 1);

        assert!(MaterialTier::Reduced.captures_backdrop());
        assert!(MaterialTier::Reduced.blurs_backdrop());
        assert!(!MaterialTier::Reduced.has_noise());
        assert!(!MaterialTier::Reduced.has_rim());
        assert_eq!(MaterialTier::Reduced.blur_scale(), 0.5);
        assert_eq!(MaterialTier::Reduced.downsample_factor(), 2);

        assert!(!MaterialTier::Flat.captures_backdrop());
        assert!(!MaterialTier::Flat.blurs_backdrop());
        assert!(!MaterialTier::Flat.has_noise());
        assert!(!MaterialTier::Flat.has_rim());
        assert_eq!(MaterialTier::Flat.blur_scale(), 0.0);
    }

    #[test]
    fn or5_degrade_and_recover() {
        assert_eq!(MaterialTier::Full.degrade(), MaterialTier::Reduced);
        assert_eq!(MaterialTier::Reduced.degrade(), MaterialTier::Flat);
        assert_eq!(MaterialTier::Flat.degrade(), MaterialTier::Flat);

        assert_eq!(MaterialTier::Flat.recover(), MaterialTier::Reduced);
        assert_eq!(MaterialTier::Reduced.recover(), MaterialTier::Full);
        assert_eq!(MaterialTier::Full.recover(), MaterialTier::Full);
    }

    #[test]
    fn or5_good_frames_keep_full_tier() {
        let mut fb = FrameBudget::new();
        for _ in 0..100 {
            let (tier, changed) = fb.record_frame(Duration::from_millis(8));
            assert_eq!(tier, MaterialTier::Full);
            assert!(!changed);
        }
    }

    #[test]
    fn or5_consecutive_misses_trigger_degradation() {
        let mut fb = FrameBudget::new();
        // BL5603: the drop needs a SUSTAINED stretch: 30 misses in a row adding up to 2 s (67 frames of 30 ms): one fewer does not trigger.
        for _ in 0..66 {
            let (tier, _) = fb.record_frame(Duration::from_millis(30));
            assert_eq!(tier, MaterialTier::Full);
        }
        // The 67th consecutive miss triggers Full → Reduced.
        let (tier, changed) = fb.record_frame(Duration::from_millis(30));
        assert_eq!(tier, MaterialTier::Reduced);
        assert!(changed);
        assert_eq!(fb.events().len(), 1);
        assert_eq!(fb.events()[0].reason, TierChangeReason::MissedFrame);
    }

    #[test]
    fn or5_degradation_continues_to_flat() {
        let mut fb = FrameBudget::new();
        // Force to Reduced first.
        fb.force_tier(MaterialTier::Reduced, TierChangeReason::Manual);
        // Three more misses → Reduced → Flat.
        for _ in 0..3 {
            fb.record_frame(Duration::from_millis(30));
        }
        assert_eq!(fb.tier(), MaterialTier::Flat);
    }

    #[test]
    fn or5_flat_does_not_degrade_further() {
        let mut fb = FrameBudget::new();
        fb.force_tier(MaterialTier::Flat, TierChangeReason::Manual);
        for _ in 0..10 {
            let (tier, changed) = fb.record_frame(Duration::from_millis(50));
            assert_eq!(tier, MaterialTier::Flat);
            assert!(!changed);
        }
    }

    #[test]
    fn or5_recovery_after_sustained_good_performance() {
        let mut fb = FrameBudget::new();
        fb.force_tier(MaterialTier::Reduced, TierChangeReason::Manual);
        // Need RECOVERY_THRESHOLD (60) consecutive good frames.
        for i in 0..RECOVERY_THRESHOLD {
            let (tier, changed) = fb.record_frame(Duration::from_millis(8));
            if i < RECOVERY_THRESHOLD - 1 {
                assert_eq!(tier, MaterialTier::Reduced);
                assert!(!changed);
            } else {
                assert_eq!(tier, MaterialTier::Full);
                assert!(changed);
            }
        }
    }

    #[test]
    fn or5_miss_resets_recovery_counter() {
        let mut fb = FrameBudget::new();
        fb.force_tier(MaterialTier::Reduced, TierChangeReason::Manual);
        // 59 good frames.
        for _ in 0..RECOVERY_THRESHOLD - 1 {
            fb.record_frame(Duration::from_millis(8));
        }
        assert_eq!(fb.tier(), MaterialTier::Reduced);
        // One miss resets the counter.
        fb.record_frame(Duration::from_millis(30));
        // Need another full RECOVERY_THRESHOLD good frames.
        for _ in 0..RECOVERY_THRESHOLD - 1 {
            let (tier, _) = fb.record_frame(Duration::from_millis(8));
            assert_eq!(tier, MaterialTier::Reduced);
        }
        let (tier, changed) = fb.record_frame(Duration::from_millis(8));
        assert_eq!(tier, MaterialTier::Full);
        assert!(changed);
    }

    #[test]
    fn or5_reduce_transparency_forces_flat() {
        let mut fb = FrameBudget::new();
        assert_eq!(fb.tier(), MaterialTier::Full);
        fb.set_reduce_transparency(true);
        assert_eq!(fb.tier(), MaterialTier::Flat);
        assert_eq!(
            fb.events().last().unwrap().reason,
            TierChangeReason::ReduceTransparency
        );
    }

    #[test]
    fn or5_reduce_transparency_override_beats_missed_frames() {
        let mut fb = FrameBudget::new();
        fb.set_reduce_transparency(true);
        // Even with good frames, stays flat.
        for _ in 0..100 {
            let (tier, _) = fb.record_frame(Duration::from_millis(5));
            assert_eq!(tier, MaterialTier::Flat);
        }
    }

    #[test]
    fn or5_low_power_caps_at_reduced() {
        let mut fb = FrameBudget::new();
        fb.set_low_power(true);
        assert_eq!(fb.tier(), MaterialTier::Reduced);
        // Good frames don't recover past Reduced while low power is on.
        for _ in 0..100 {
            let (tier, _) = fb.record_frame(Duration::from_millis(5));
            assert_eq!(tier, MaterialTier::Reduced);
        }
    }

    #[test]
    fn or5_low_power_off_allows_recovery() {
        let mut fb = FrameBudget::new();
        fb.set_low_power(true);
        assert_eq!(fb.tier(), MaterialTier::Reduced);
        fb.set_low_power(false);
        // Now recovery can happen after enough good frames.
        for _ in 0..RECOVERY_THRESHOLD {
            fb.record_frame(Duration::from_millis(5));
        }
        assert_eq!(fb.tier(), MaterialTier::Full);
    }

    #[test]
    fn or5_events_capped_at_max() {
        let mut fb = FrameBudget::new();
        // Generate many tier changes by toggling reduce_transparency.
        for _ in 0..MAX_EVENTS + 20 {
            fb.set_reduce_transparency(true);
            fb.set_reduce_transparency(false);
        }
        assert!(fb.events().len() <= MAX_EVENTS);
    }

    #[test]
    fn or5_frame_stats() {
        let mut fb = FrameBudget::new();
        for ms in [5.0, 10.0, 15.0, 20.0, 25.0] {
            fb.record_frame(Duration::from_secs_f64(ms / 1000.0));
        }
        let s = fb.stats();
        assert_eq!(s.count, 5);
        assert!((s.min - 5.0).abs() < 0.01);
        assert!((s.max - 25.0).abs() < 0.01);
        assert!((s.avg - 15.0).abs() < 0.01);
        // DEFAULT_MISS_THRESHOLD_MS = 16.67 * 1.5 = 25.005. None of [5,10,15,20,25] exceed it.
        assert_eq!(s.missed, 0);
    }

    #[test]
    fn or5_frame_stats_missed_count() {
        let mut fb = FrameBudget::new();
        for ms in [5.0, 10.0, 30.0, 40.0] {
            fb.record_frame(Duration::from_secs_f64(ms / 1000.0));
        }
        let s = fb.stats();
        assert_eq!(s.missed, 2); // 30ms and 40ms exceed 25.005ms
    }

    #[test]
    fn or5_labels() {
        assert_eq!(MaterialTier::Full.label(), "full");
        assert_eq!(MaterialTier::Reduced.label(), "reduced");
        assert_eq!(MaterialTier::Flat.label(), "flat");
        assert_eq!(TierChangeReason::MissedFrame.label(), "missed_frame");
        assert_eq!(TierChangeReason::Recovery.label(), "recovery");
    }

    /// BL1456: reduce-transparency mode forces Flat tier immediately,
    /// removing all blur, shadows, backdrop capture, noise and rim effects.
    /// Materials become solid opaque fills with no transparency.
    #[test]
    fn bl1456_reduce_transparency_forces_flat_tier_no_blur_no_shadows() {
        let mut fb = FrameBudget::new();
        // Start at Full tier (the default).
        assert_eq!(fb.tier(), MaterialTier::Full);
        assert!(fb.tier().blurs_backdrop());
        assert!(fb.tier().captures_backdrop());
        assert!(fb.tier().has_noise());
        assert!(fb.tier().has_rim());
        assert_eq!(fb.tier().blur_scale(), 1.0);

        // Enable reduce-transparency: must force Flat immediately.
        fb.set_reduce_transparency(true);
        assert_eq!(fb.tier(), MaterialTier::Flat,
            "BL1456: reduce-transparency must force Flat tier");

        // Flat tier: no blur, no shadows, no backdrop, no noise, no rim.
        assert!(!fb.tier().blurs_backdrop(),
            "BL1456: Flat tier must not blur backdrop");
        assert!(!fb.tier().captures_backdrop(),
            "BL1456: Flat tier must not capture backdrop");
        assert!(!fb.tier().has_noise(),
            "BL1456: Flat tier must not have noise texture");
        assert!(!fb.tier().has_rim(),
            "BL1456: Flat tier must not have rim lighting");
        assert_eq!(fb.tier().blur_scale(), 0.0,
            "BL1456: Flat tier blur scale must be zero (no shadows)");

        // Even if frames are fast, reduce-transparency keeps Flat.
        for _ in 0..100 {
            let (tier, _) = fb.record_frame(Duration::from_millis(5));
            assert_eq!(tier, MaterialTier::Flat,
                "BL1456: fast frames must not recover from reduce-transparency");
        }
    }

    /// BL1456: reduce-transparency overrides performance-based tier recovery.
    /// Even after sustained good frames that would normally recover to Full,
    /// the accessibility setting keeps materials solid and shadow-free.
    #[test]
    fn bl1456_reduce_transparency_overrides_performance_recovery() {
        let mut fb = FrameBudget::new();

        // Degrade to Reduced via missed frames first (BL5603: a sustained stretch, 80 frames of 30 ms).
        for _ in 0..80 {
            fb.record_frame(Duration::from_millis(30));
        }
        assert_ne!(fb.tier(), MaterialTier::Full);

        // Now enable reduce-transparency: forces Flat regardless of current tier.
        fb.set_reduce_transparency(true);
        assert_eq!(fb.tier(), MaterialTier::Flat);

        // Record many good frames — performance recovery must NOT override a11y.
        for _ in 0..200 {
            let (tier, _) = fb.record_frame(Duration::from_millis(8));
            assert_eq!(tier, MaterialTier::Flat,
                "BL1456: reduce-transparency must prevent performance-based recovery");
        }

        // Disable reduce-transparency: tier recovers to Reduced (not Full).
        fb.set_reduce_transparency(false);
        assert_eq!(fb.tier(), MaterialTier::Reduced,
            "BL1456: disabling reduce-transparency recovers to Reduced, not Full");
        // Now blur and backdrop are available again (but not noise/rim at Reduced).
        assert!(fb.tier().blurs_backdrop());
        assert!(fb.tier().captures_backdrop());
        assert!(!fb.tier().has_noise());
    }

    /// BL1456: Flat tier produces solid surfaces — blur_scale is exactly 0.0
    /// and downsample_factor is 1 (no backdrop processing at all), confirming
    /// all materials render as opaque fills without any transparency effects.
    #[test]
    fn bl1456_flat_tier_surfaces_are_solid_no_transparency() {
        let tier = MaterialTier::Flat;

        // Solid surface: no blur whatsoever.
        assert_eq!(tier.blur_scale(), 0.0,
            "BL1456: Flat tier must have zero blur scale for solid surfaces");

        // No backdrop processing: downsample factor is irrelevant but must be 1.
        assert_eq!(tier.downsample_factor(), 1,
            "BL1456: Flat tier must not process backdrop");

        // All visual effects disabled: shadows (blur), noise, rim lighting.
        assert!(!tier.blurs_backdrop());
        assert!(!tier.captures_backdrop());
        assert!(!tier.has_noise());
        assert!(!tier.has_rim());

        // Verify via FrameBudget that set_reduce_transparency(true) produces
        // a tier change event with the correct reason.
        let mut fb = FrameBudget::new();
        fb.set_reduce_transparency(true);
        let events = fb.events();
        assert!(!events.is_empty(),
            "BL1456: enabling reduce-transparency must record a tier change event");
        assert_eq!(events.last().unwrap().reason, TierChangeReason::ReduceTransparency,
            "BL1456: tier change reason must be ReduceTransparency");
        assert_eq!(events.last().unwrap().to, MaterialTier::Flat,
            "BL1456: tier change target must be Flat");
    }

    // ---- BL1546: missed-frame accounting and declared degradation ----------------------------------------------------

    #[test]
    fn consecutive_misses_degrade_shadow_then_blur_then_animation() {
        let mut l = MissLedger::new();
        let deadline = Duration::from_micros(16_667);
        let took = Duration::from_millis(25);
        let mut steps = Vec::new();
        for i in 0..5 {
            let client = if i % 2 == 0 { "browser" } else { "editor" };
            match l.submit(0, client, took, deadline, true, MissCause::RasterOverrun) {
                FrameOutcome::Missed { step } => steps.push(step),
                other => panic!("frame {i} should have missed: {other:?}"),
            }
        }
        assert_eq!(
            steps,
            vec![Some(Degradation::DropShadow), Some(Degradation::DropBlur), Some(Degradation::DropAnimation), None, None],
            "shadow, then blur, then animation, then nothing left to drop"
        );
        assert!(Degradation::ORDER.iter().all(|d| l.is_dropped(*d)));
        // one attributed record per miss
        assert_eq!(l.misses().len(), 5);
        assert_eq!((l.misses_for("browser"), l.misses_for("editor")), (3, 2));
        let m = &l.misses()[0];
        assert_eq!((m.display, m.client.as_str(), m.cause), (0, "browser", MissCause::RasterOverrun));
        assert!((m.deadline_ms - 16.667).abs() < 1e-3 && (m.took_ms - 25.0).abs() < 1e-9);
    }

    #[test]
    fn a_missing_target_timestamp_defers_the_frame() {
        let mut l = MissLedger::new();
        let out = l.submit(1, "video", Duration::from_millis(25), Duration::from_millis(8), false, MissCause::LateClientFence);
        assert_eq!(out, FrameOutcome::Deferred);
        assert_eq!((l.presented(), l.deferred()), (0, 1), "deferred, not presented");
        assert!(l.misses().is_empty(), "a deferral is not a miss and costs no degradation");
        assert!(!l.is_dropped(Degradation::DropShadow));
        // the next tick has its timestamp and the frame is presented
        let out = l.submit(1, "video", Duration::from_millis(5), Duration::from_millis(8), true, MissCause::LateClientFence);
        assert_eq!(out, FrameOutcome::OnTime);
        assert_eq!(l.presented(), 1);
    }

    #[test]
    fn sustained_good_frames_give_the_features_back_in_reverse_order() {
        let mut l = MissLedger::new();
        let (slow, fast, deadline) = (Duration::from_millis(25), Duration::from_millis(5), Duration::from_millis(16));
        for _ in 0..2 {
            l.submit(0, "a", slow, deadline, true, MissCause::RasterOverrun);
        }
        assert!(l.is_dropped(Degradation::DropShadow) && l.is_dropped(Degradation::DropBlur));
        for _ in 0..60 {
            l.submit(0, "a", fast, deadline, true, MissCause::RasterOverrun);
        }
        assert!(l.is_dropped(Degradation::DropShadow) && !l.is_dropped(Degradation::DropBlur), "blur comes back first");
        for _ in 0..60 {
            l.submit(0, "a", fast, deadline, true, MissCause::RasterOverrun);
        }
        assert!(!l.is_dropped(Degradation::DropShadow));
        assert_eq!(l.misses().len(), 2, "recovery does not erase the record");
    }

    // ---- BL1549: thermal degradation, Reduce transparency and the opaque approximation --------------------------------

    #[test]
    fn thermal_pressure_steps_class_4_to_3_then_opaque_with_one_event_each() {
        let mut g = MaterialGovernor::new();
        g.register(1, "glass").unwrap();
        g.register(2, "hud").unwrap();
        g.register(3, "menu").unwrap(); // class 2: untouched
        g.register(4, "rail").unwrap(); // class 3: untouched
        assert_eq!(g.resolved(1), Some(ResolvedMaterial::Class(4)));
        g.set_thermal(ThermalStage::Nominal);
        assert!(g.events().is_empty());
        g.set_thermal(ThermalStage::Throttled);
        assert_eq!((g.resolved(1), g.resolved(2)), (Some(ResolvedMaterial::Class(3)), Some(ResolvedMaterial::Class(3))));
        assert_eq!((g.resolved(3), g.resolved(4)), (Some(ResolvedMaterial::Class(2)), Some(ResolvedMaterial::Class(3))));
        assert_eq!(g.events().len(), 2, "one MaterialDegraded per degraded surface");
        // BL5323: thermal Critical caps at Class(2) (frosted), not Opaque.
        g.set_thermal(ThermalStage::Critical);
        assert_eq!((g.resolved(1), g.resolved(2)), (Some(ResolvedMaterial::Class(2)), Some(ResolvedMaterial::Class(2))));
        assert_eq!(g.events().len(), 4);
        let e = &g.events()[2];
        assert_eq!((e.surface, e.from, e.to, e.reason), (1, ResolvedMaterial::Class(3), ResolvedMaterial::Class(2), TierChangeReason::ThermalPressure));
        let first = &g.events()[0];
        assert_eq!((first.from, first.to), (ResolvedMaterial::Class(4), ResolvedMaterial::Class(3)));
        // the same stage again records nothing
        g.set_thermal(ThermalStage::Critical);
        assert_eq!(g.events().len(), 4);
        // cooling restores, also on the record
        g.set_thermal(ThermalStage::Nominal);
        assert_eq!(g.resolved(1), Some(ResolvedMaterial::Class(4)));
    }

    #[test]
    fn reduce_transparency_resolves_every_material_to_opaque_and_records_it() {
        let mut g = MaterialGovernor::new();
        for (i, t) in material_tokens::MATERIALS.iter().enumerate() {
            g.register(i as u64, t.name).unwrap();
        }
        g.set_reduce_transparency(true);
        assert!((0..14).all(|i| g.resolved(i) == Some(ResolvedMaterial::Opaque)));
        assert_eq!(g.events().len(), 14);
        assert!(g.events().iter().all(|e| e.reason == TierChangeReason::ReduceTransparency));
        g.set_reduce_transparency(false);
        assert_eq!(g.resolved(0), Some(ResolvedMaterial::Class(2)));
    }

    /// The glass result over a plate: the plate blurred (a flat plate is its own blur) under the material's tint.
    fn glass_over(plate: [u8; 3], tint: [u8; 3], alpha: f64) -> [u8; 3] {
        let m = |p: u8, t: u8| (p as f64 * (1.0 - alpha) + t as f64 * alpha).round() as u8;
        [m(plate[0], tint[0]), m(plate[1], tint[1]), m(plate[2], tint[2])]
    }

    #[test]
    fn every_material_has_an_opaque_pair_from_the_theme_with_contrast_no_worse_than_the_worst_glass() {
        let tokens = sankasi_ui::theme::tokens();
        // worst-case plates under the material: black, white, mid grey and a saturated red and green
        let plates: [[u8; 3]; 5] = [[0, 0, 0], [255, 255, 255], [128, 128, 128], [230, 30, 30], [30, 230, 30]];
        for mode in ["dark", "light"] {
            let fg = {
                let hex = tokens["color"][mode]["fg"].as_str().unwrap().trim_start_matches('#').to_string();
                let v = u32::from_str_radix(&hex, 16).unwrap();
                [(v >> 16) as u8, (v >> 8) as u8, v as u8]
            };
            for t in material_tokens::MATERIALS.iter() {
                let pair = opaque_pair(t.name).unwrap_or_else(|| panic!("{} has no opaque pair", t.name));
                let opaque = if mode == "dark" { pair.dark } else { pair.light };
                // the glass tints with the same role at the theme's alpha (0.72 for the bar and popover material)
                let alpha = 0.72;
                let worst = plates.iter().map(|p| contrast_ratio(fg, glass_over(*p, opaque, alpha))).fold(f64::MAX, f64::min);
                let got = contrast_ratio(fg, opaque);
                assert!(got + 1e-9 >= worst, "{mode} {}: opaque {got:.2} < worst glass {worst:.2}", t.name);
                // luminance of the opaque pair lies within the glass range over black and white plates
                let (lo, hi) = (relative_luminance(glass_over([0, 0, 0], opaque, alpha)), relative_luminance(glass_over([255, 255, 255], opaque, alpha)));
                let l = relative_luminance(opaque);
                assert!(l >= lo - 1e-9 && l <= hi + 1e-9, "{mode} {}: luminance {l} outside {lo}..{hi}", t.name);
            }
        }
        assert!(opaque_pair("nope").is_none());
    }

 /// BL5323 (owner/pc4-glass-tier): glass never degrades below frosted+rim.
 /// Reduced keeps rim lighting and full blur radius (using downsampled
 /// backdrop instead of halving blur). Missed frames alone never reach
 /// Flat — only Reduce transparency triggers Flat.
 #[test]
 fn bl5323_reduced_keeps_rim_and_full_blur_miss_floor_is_reduced() {
 // Reduced must keep rim and full blur scale.
 assert!(MaterialTier::Reduced.has_rim(), "BL5323: Reduced must keep rim");
 assert!((MaterialTier::Reduced.blur_scale() - 1.0).abs() < 1e-9,
 "BL5323: Reduced must keep full blur scale (1.0), got {}", MaterialTier::Reduced.blur_scale());
 // Reduced still uses downsampled backdrop for cheaper blur.
 assert_eq!(MaterialTier::Reduced.downsample_factor(), 2,
 "BL5323: Reduced uses 2× downsample for cheaper blur");
 // Flat drops rim and blur (only for Reduce transparency).
 assert!(!MaterialTier::Flat.has_rim(), "BL5323: Flat drops rim");
 assert!((MaterialTier::Flat.blur_scale()).abs() < 1e-9,
 "BL5323: Flat has zero blur scale");
 // FrameBudget default miss_floor is Reduced, not Flat.
 let fb = FrameBudget::new();
 assert_eq!(fb.miss_floor, MaterialTier::Reduced,
 "BL5323: miss_floor must be Reduced so missed frames never reach Flat");
 // Simulate sustained missed frames: must stop at Reduced, never Flat.
 let mut fb = FrameBudget::new();
 let miss = Duration::from_millis(50); // well above any threshold
 for _ in 0..20 {
 fb.record_frame(miss);
 }
 assert_ne!(fb.tier(), MaterialTier::Flat,
 "BL5323: sustained misses must not reach Flat; got {:?}", fb.tier());
 assert!(fb.tier() == MaterialTier::Reduced || fb.tier() == MaterialTier::Full,
 "BL5323: tier after misses must be Reduced or Full, got {:?}", fb.tier());
 // Reduce transparency override still forces Flat.
 fb.set_reduce_transparency(true);
 let (tier, _) = fb.record_frame(Duration::from_millis(1));
 assert_eq!(tier, MaterialTier::Flat,
 "BL5323: Reduce transparency must force Flat");
 }

 /// BL5323: thermal degradation via MaterialGovernor never resolves any
 /// surface to Opaque — only Reduce transparency does. Thermal Critical
 /// caps at Class(2) (frosted material with blur), so glass always retains
 /// visible frost and rim even under sustained thermal pressure.
 #[test]
 fn bl5323_thermal_never_resolves_to_opaque() {
 let mut g = MaterialGovernor::new();
 // Register surfaces across all cost classes (1–4).
 for (i, t) in material_tokens::MATERIALS.iter().enumerate() {
 g.register(i as u64, t.name).unwrap();
 }
 // Step through every thermal stage; none should produce Opaque.
 for stage in [ThermalStage::Nominal, ThermalStage::Throttled, ThermalStage::Critical] {
 g.set_thermal(stage);
 for i in 0..material_tokens::MATERIALS.len() {
 let resolved = g.resolved(i as u64).expect("surface must be registered");
 assert_ne!(resolved, ResolvedMaterial::Opaque,
 "BL5323: thermal {:?} must not resolve surface {} ({}) to Opaque",
 stage, i, material_tokens::MATERIALS[i].name);
 }
 }
 // Reduce transparency is the ONLY path that produces Opaque.
 g.set_reduce_transparency(true);
 assert!(g.resolved(0) == Some(ResolvedMaterial::Opaque),
 "BL5323: Reduce transparency must still resolve to Opaque");
 }
}

/// BL5603 (owner, the test laptop): the governor never drops the tier for one slow frame or a short burst, only after a SUSTAINED stretch, and never to Flat
/// (no blur) from misses alone on any renderer.
#[cfg(test)]
mod bl5603_tests {
    use super::*;

    fn ms(v: f64) -> Duration {
        Duration::from_secs_f64(v / 1000.0)
    }

    #[test]
    fn bl5603_one_slow_frame_or_a_short_burst_never_drops_the_tier() {
        let mut fb = FrameBudget::new();
        // one 290 ms frame (the test laptop's worst), then good frames
        fb.record_frame(ms(290.0));
        assert_eq!(fb.tier(), MaterialTier::Full, "one slow frame");
        for _ in 0..5 {
            fb.record_frame(ms(5.0));
        }
        // a burst of 29 misses in a row (one under the count)
        for _ in 0..(CONSECUTIVE_MISS_THRESHOLD - 1) {
            fb.record_frame(ms(97.0));
        }
        assert_eq!(fb.tier(), MaterialTier::Full, "{} misses in a row", CONSECUTIVE_MISS_THRESHOLD - 1);
        // a good frame resets the run: another 29 do not add to the first 29
        fb.record_frame(ms(5.0));
        for _ in 0..(CONSECUTIVE_MISS_THRESHOLD - 1) {
            fb.record_frame(ms(97.0));
        }
        assert_eq!(fb.tier(), MaterialTier::Full, "the run restarted after a good frame");
        // 30 misses in a row that add up to less than the sustained time (30 x 50 ms = 1.5 s) still do not drop it
        let mut fb = FrameBudget::new();
        for _ in 0..CONSECUTIVE_MISS_THRESHOLD {
            fb.record_frame(ms(50.0));
        }
        assert_eq!(fb.tier(), MaterialTier::Full, "30 misses worth {} ms are not sustained", 30 * 50);
    }

    #[test]
    fn bl5603_a_sustained_stretch_drops_one_step_and_the_floor_keeps_the_blur() {
        for class in [GpuClass::Hardware, GpuClass::Software] {
            let mut fb = FrameBudget::new();
            let mut sup = TierSupervisor::new(Instant::now(), Duration::ZERO, class, &mut fb);
            let now = Instant::now();
            // 30 frames of 97 ms in a row: 2.9 s of misses: Full -> Reduced
            for _ in 0..CONSECUTIVE_MISS_THRESHOLD {
                sup.record(&mut fb, ms(97.0), now);
            }
            assert_eq!(fb.tier(), MaterialTier::Reduced, "{class:?}: a sustained stretch drops one step");
            // however long it goes on, missed frames alone never reach Flat: the blur stays
            for _ in 0..600 {
                sup.record(&mut fb, ms(200.0), now);
            }
            assert_eq!(fb.tier(), MaterialTier::Reduced, "{class:?}: misses alone never take the blur away");
            assert!(fb.tier().blurs_backdrop() && fb.tier().has_rim());
        }
    }
}
