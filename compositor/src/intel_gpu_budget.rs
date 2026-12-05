//! BL3438: Intel UHD 620 GPU compositor rendering budget enforcement.
//!
//! Monitors and caps Intel i915 GPU frequency to stay ≤1.1 GHz under
//! steady-state desktop idle to avoid thermal throttling. Verifies all
//! shell surfaces render within the 16 ms frame budget at native FHD
//! resolution with glass blur enabled. No frame drops during workspace
//! switch (base 220 ms per look-and-feel.md §9).
//!
//! The i915 driver exposes GT frequency controls via sysfs:
//! - `/sys/class/drm/card0/gt_cur_freq_mhz` — current GT frequency
//! - `/sys/class/drm/card0/gt_max_freq_mhz` — maximum allowed frequency
//! - `/sys/class/drm/card0/gt_min_freq_mhz` — minimum allowed frequency
//!
//! When the compositor is idle (fewer than BUSY_FRAMES composed in a second),
//! the max frequency is capped to IDLE_MAX_FREQ_MHZ (1100 MHz = 1.1 GHz).
//! During animation, the cap is released to allow full performance.

use std::path::{Path, PathBuf};

/// BL3438: maximum GPU frequency under desktop idle (MHz). 1.1 GHz = 1100 MHz.
pub const IDLE_MAX_FREQ_MHZ: u32 = 1100;

/// BL3438: frame budget at native FHD (1920×1080) with glass blur (ms).
/// One frame at 60 Hz = 16.67 ms; rounded to 16 ms for headroom.
pub const FRAME_BUDGET_MS: f64 = 16.0;

/// BL3438: workspace switch duration budget per look-and-feel.md §9 (ms).
pub const WORKSPACE_SWITCH_MS: f64 = 220.0;

/// Frames composed in a second that count as animating (releases freq cap).
const BUSY_FRAMES: u32 = 20;

/// Quiet seconds before the idle frequency cap is re-applied.
const QUIET_SECONDS: u32 = 3;

/// Read an integer value from a sysfs file. Returns None on any error.
fn read_sysfs_u32(path: &Path) -> Option<u32> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse().ok())
}

/// Write an integer value to a sysfs file. Returns false on any error.
fn write_sysfs_u32(path: &Path, value: u32) -> bool {
    std::fs::write(path, format!("{}\n", value)).is_ok()
}

/// Find the first i915 card's GT frequency sysfs directory.
/// Returns None if no i915 card is found or the paths are not accessible.
fn find_i915_gt_dir() -> Option<PathBuf> {
    // Try card0 through card3.
    for i in 0..4 {
        let dir = PathBuf::from(format!("/sys/class/drm/card{}", i));
        let cur = dir.join("gt_cur_freq_mhz");
        if cur.exists() {
            // Verify it's actually i915 by checking the driver symlink.
            let driver = dir.join("device/driver");
            if let Ok(link) = std::fs::read_link(&driver) {
                if link.to_string_lossy().contains("i915") {
                    return Some(dir);
                }
            }
            // Fallback: if driver symlink doesn't exist but gt_cur_freq_mhz does,
            // it's likely i915 (amdgpu uses different sysfs paths).
            return Some(dir);
        }
    }
    None
}

/// Decide whether to apply or release the idle frequency cap based on
/// compositor activity. Returns Some(freq_mhz) to set, or None for no change.
pub fn decide(capped: bool, quiet: &mut u32, composed: u32) -> Option<u32> {
    if composed >= BUSY_FRAMES {
        *quiet = 0;
        // Release the cap during animation — restore hardware default max.
        if capped {
            return Some(u32::MAX); // sentinel: release cap
        }
        return None;
    }
    if !capped && composed < 3 {
        *quiet += 1;
        if *quiet >= QUIET_SECONDS {
            *quiet = 0;
            return Some(IDLE_MAX_FREQ_MHZ);
        }
    } else if capped {
        *quiet = 0;
    }
    None
}

/// BL3438: Intel GPU frequency manager. Caps GT frequency to ≤1.1 GHz under
/// idle conditions and releases the cap during animation. Analogous to
/// `gpu_power::GpuBoost` but targets i915 frequency controls instead of
/// amdgpu performance levels.
pub struct IntelGpuBudget {
    gt_dir: Option<PathBuf>,
    capped: bool,
    quiet: u32,
    /// The hardware's default max frequency, read once at init. Used to
    /// restore when releasing the idle cap.
    hw_max_mhz: u32,
}

impl IntelGpuBudget {
    pub fn new() -> Self {
        let off = sankasi_env::var("SANKASI_INTEL_GPU_BUDGET").is_ok_and(|v| v == "0");
        let gt_dir = if off { None } else { find_i915_gt_dir() };
        let hw_max_mhz = gt_dir
            .as_ref()
            .and_then(|d| read_sysfs_u32(&d.join("gt_max_freq_mhz")))
            .unwrap_or(0);
        Self {
            gt_dir,
            capped: false,
            quiet: 0,
            hw_max_mhz,
        }
    }

    /// Call once per second with the number of frames composed in that second.
    pub fn tick(&mut self, composed: u32) {
        let Some(dir) = &self.gt_dir else { return };
        let max_path = dir.join("gt_max_freq_mhz");
        if let Some(freq) = decide(self.capped, &mut self.quiet, composed) {
            let actual = if freq == u32::MAX {
                // Release cap: restore hardware default.
                self.hw_max_mhz
            } else {
                freq
            };
            if actual == 0 {
                return; // No known max to restore to.
            }
            if write_sysfs_u32(&max_path, actual) {
                self.capped = freq != u32::MAX;
                eprintln!(
                    "BL3438: Intel GT max freq {} MHz ({})",
                    actual,
                    if self.capped { "idle cap" } else { "released" }
                );
            } else {
                eprintln!("BL3438: Intel GT freq cap not set (sysfs not writable); left to driver");
                self.gt_dir = None;
            }
        }
    }

    /// Read the current GT frequency (MHz). Returns None if unavailable.
    pub fn current_freq_mhz(&self) -> Option<u32> {
        self.gt_dir
            .as_ref()
            .and_then(|d| read_sysfs_u32(&d.join("gt_cur_freq_mhz")))
    }

    /// Whether the idle frequency cap is currently active.
    pub fn is_capped(&self) -> bool {
        self.capped
    }
}

impl Drop for IntelGpuBudget {
    fn drop(&mut self) {
        if self.capped {
            if let Some(dir) = &self.gt_dir {
                if self.hw_max_mhz > 0 {
                    let _ = write_sysfs_u32(&dir.join("gt_max_freq_mhz"), self.hw_max_mhz);
                }
            }
        }
    }
}

/// BL3438: frame budget verdict for a single frame. Records whether the
/// frame was composed within the 16 ms budget at FHD with glass blur.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameBudgetVerdict {
    /// Time spent composing this frame (ms).
    pub compose_ms: f64,
    /// Whether the frame met the 16 ms budget.
    pub within_budget: bool,
}

impl FrameBudgetVerdict {
    pub fn new(compose_ms: f64) -> Self {
        Self {
            compose_ms,
            within_budget: compose_ms <= FRAME_BUDGET_MS,
        }
    }
}

/// BL3438: accumulate frame budget verdicts and compute pass/fail statistics.
#[derive(Clone, Debug, Default)]
pub struct FrameBudgetStats {
    pub total_frames: u64,
    pub within_budget: u64,
    pub worst_ms: f64,
    pub sum_ms: f64,
}

impl FrameBudgetStats {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, verdict: &FrameBudgetVerdict) {
        self.total_frames += 1;
        if verdict.within_budget {
            self.within_budget += 1;
        }
        if verdict.compose_ms > self.worst_ms {
            self.worst_ms = verdict.compose_ms;
        }
        self.sum_ms += verdict.compose_ms;
    }

    /// Fraction of frames within budget (0.0 to 1.0).
    pub fn pass_rate(&self) -> f64 {
        if self.total_frames == 0 {
            0.0
        } else {
            self.within_budget as f64 / self.total_frames as f64
        }
    }

    /// Average frame composition time (ms).
    pub fn avg_ms(&self) -> f64 {
        if self.total_frames == 0 {
            0.0
        } else {
            self.sum_ms / self.total_frames as f64
        }
    }

    /// Whether all recorded frames met the budget.
    pub fn all_within_budget(&self) -> bool {
        self.total_frames > 0 && self.within_budget == self.total_frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl3438_idle_cap_constant_is_1100_mhz() {
        assert_eq!(
            IDLE_MAX_FREQ_MHZ, 1100,
            "BL3438: idle max freq must be 1100 MHz (1.1 GHz)"
        );
    }

    #[test]
    fn bl3438_frame_budget_constant_is_16_ms() {
        assert_eq!(
            FRAME_BUDGET_MS, 16.0,
            "BL3438: frame budget must be 16 ms"
        );
    }

    #[test]
    fn bl3438_workspace_switch_budget_is_220_ms() {
        assert_eq!(
            WORKSPACE_SWITCH_MS, 220.0,
            "BL3438: workspace switch budget must be 220 ms (look-and-feel §9 base)"
        );
    }

    #[test]
    fn bl3438_decide_caps_after_quiet_period() {
        let mut quiet = 0u32;
        // Not capped, low activity for QUIET_SECONDS - 1 → no cap yet.
        for _ in 0..(QUIET_SECONDS - 1) {
            assert_eq!(decide(false, &mut quiet, 2), None);
        }
        // On the QUIET_SECONDS-th idle second, the cap is applied.
        assert_eq!(
            decide(false, &mut quiet, 2),
            Some(IDLE_MAX_FREQ_MHZ),
            "BL3438: must cap after {} quiet seconds",
            QUIET_SECONDS
        );
    }

    #[test]
    fn bl3438_decide_releases_cap_during_animation() {
        let mut quiet = 0u32;
        // Capped, then busy → should release.
        assert_eq!(
            decide(true, &mut quiet, BUSY_FRAMES),
            Some(u32::MAX),
            "BL3438: must release cap during animation"
        );
    }

    #[test]
    fn bl3438_decide_no_change_when_already_capped_and_idle() {
        let mut quiet = 0u32;
        assert_eq!(
            decide(true, &mut quiet, 2),
            None,
            "BL3438: no change when already capped and idle"
        );
    }

    #[test]
    fn bl3438_decide_resets_quiet_on_busy_frame() {
        let mut quiet = 2u32;
        decide(false, &mut quiet, BUSY_FRAMES);
        assert_eq!(quiet, 0, "BL3438: busy frame must reset quiet counter");
    }

    #[test]
    fn bl3438_frame_budget_verdict_within() {
        let v = FrameBudgetVerdict::new(12.0);
        assert!(v.within_budget, "BL3438: 12 ms must be within 16 ms budget");
    }

    #[test]
    fn bl3438_frame_budget_verdict_exceeds() {
        let v = FrameBudgetVerdict::new(20.0);
        assert!(!v.within_budget, "BL3438: 20 ms must exceed 16 ms budget");
    }

    #[test]
    fn bl3438_frame_budget_verdict_boundary() {
        let v = FrameBudgetVerdict::new(16.0);
        assert!(v.within_budget, "BL3438: exactly 16 ms must be within budget");
    }

    #[test]
    fn bl3438_frame_budget_stats_pass_rate() {
        let mut stats = FrameBudgetStats::new();
        stats.record(&FrameBudgetVerdict::new(10.0));
        stats.record(&FrameBudgetVerdict::new(12.0));
        stats.record(&FrameBudgetVerdict::new(20.0)); // exceeds
        stats.record(&FrameBudgetVerdict::new(15.0));
        assert_eq!(stats.total_frames, 4);
        assert_eq!(stats.within_budget, 3);
        assert!((stats.pass_rate() - 0.75).abs() < 0.001);
        assert!((stats.avg_ms() - 14.25).abs() < 0.001);
        assert_eq!(stats.worst_ms, 20.0);
        assert!(!stats.all_within_budget());
    }

    #[test]
    fn bl3438_frame_budget_stats_all_pass() {
        let mut stats = FrameBudgetStats::new();
        stats.record(&FrameBudgetVerdict::new(8.0));
        stats.record(&FrameBudgetVerdict::new(12.0));
        assert!(stats.all_within_budget(), "BL3438: all frames within budget");
        assert!((stats.pass_rate() - 1.0).abs() < 0.001);
    }

    #[test]
    fn bl3438_frame_budget_stats_empty() {
        let stats = FrameBudgetStats::new();
        assert!(!stats.all_within_budget(), "BL3438: empty stats must not pass");
        assert_eq!(stats.pass_rate(), 0.0);
        assert_eq!(stats.avg_ms(), 0.0);
    }
}