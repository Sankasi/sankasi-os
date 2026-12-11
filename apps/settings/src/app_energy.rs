//! BL2845: Per-application energy impact for Settings > Battery > App Usage.
//!
//! Lists apps sorted by energy impact over last 24 h: app icon (24×24 px),
//! name (`headline` 13/20 w600), impact bar (6 px tall, gradient from
//! `success` low to `danger` high), numeric score (0–100, `caption` 12/16
//! `text_muted`); clicking app expands detail: CPU time, wake locks, network
//! bytes, GPU time; high-impact apps (>70) show amber warning badge with
//! tooltip "High energy usage".
//!
//! Design decision: numeric score enables comparison across apps.

/// BL2845: threshold above which an app is considered high-impact.
pub const HIGH_IMPACT_THRESHOLD: u32 = 70;

/// BL2845: height of the energy impact bar in pixels.
pub const IMPACT_BAR_HEIGHT_PX: u32 = 6;

/// BL2845: size of the app icon in pixels.
pub const APP_ICON_SIZE_PX: u32 = 24;

/// BL2845: detailed energy metrics for a single application.
#[derive(Debug, Clone, PartialEq)]
pub struct AppEnergyDetail {
    /// CPU time consumed in seconds over the measurement window.
    pub cpu_time_secs: f64,
    /// Number of wake locks held.
    pub wake_locks: u32,
    /// Network bytes transferred (sent + received).
    pub network_bytes: u64,
    /// GPU time consumed in seconds over the measurement window.
    pub gpu_time_secs: f64,
}

impl Default for AppEnergyDetail {
    fn default() -> Self {
        Self {
            cpu_time_secs: 0.0,
            wake_locks: 0,
            network_bytes: 0,
            gpu_time_secs: 0.0,
        }
    }
}

/// BL2845: one row in the App Usage list.
#[derive(Debug, Clone, PartialEq)]
pub struct AppEnergyEntry {
    /// Application identifier (desktop file stem or executable name).
    pub app_id: String,
    /// Human-readable application name.
    pub app_name: String,
    /// Energy impact score (0–100), computed from weighted metrics.
    pub score: u32,
    /// Detailed breakdown of energy-consuming activities.
    pub detail: AppEnergyDetail,
}

impl AppEnergyEntry {
    /// Whether this app exceeds the high-impact threshold.
    pub fn is_high_impact(&self) -> bool {
        self.score > HIGH_IMPACT_THRESHOLD
    }

    /// Tooltip text for high-impact apps.
    pub fn warning_tooltip(&self) -> Option<&'static str> {
        if self.is_high_impact() {
            Some("High energy usage")
        } else {
            None
        }
    }
}

/// BL2845: compute an energy impact score (0–100) from raw metrics.
///
/// Weights: CPU time 40%, wake locks 20%, network bytes 20%, GPU time 20%.
/// Each metric is normalized against a reference maximum to produce a 0–100
/// component, then combined with weights and clamped to [0, 100].
pub fn compute_score(detail: &AppEnergyDetail) -> u32 {
    // Reference maxima for normalization (24-hour window).
    const MAX_CPU_SECS: f64 = 3600.0 * 24.0; // 24 hours of CPU
    const MAX_WAKE_LOCKS: f64 = 1000.0;
    const MAX_NETWORK_BYTES: f64 = 10.0 * 1024.0 * 1024.0 * 1024.0; // 10 GB
    const MAX_GPU_SECS: f64 = 3600.0 * 24.0; // 24 hours of GPU

    let cpu_norm = (detail.cpu_time_secs / MAX_CPU_SECS).min(1.0) * 100.0;
    let wake_norm = (detail.wake_locks as f64 / MAX_WAKE_LOCKS).min(1.0) * 100.0;
    let net_norm = (detail.network_bytes as f64 / MAX_NETWORK_BYTES).min(1.0) * 100.0;
    let gpu_norm = (detail.gpu_time_secs / MAX_GPU_SECS).min(1.0) * 100.0;

    let weighted = cpu_norm * 0.40 + wake_norm * 0.20 + net_norm * 0.20 + gpu_norm * 0.20;
    (weighted.round() as u32).clamp(0, 100)
}

/// BL2845: sort entries by score descending (highest impact first).
pub fn sort_by_impact(entries: &mut [AppEnergyEntry]) {
    entries.sort_by_key(|a| std::cmp::Reverse(a.score));
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2845_tests {
    use super::*;

    #[test]
    fn bl2845_high_impact_threshold_is_70() {
        assert_eq!(HIGH_IMPACT_THRESHOLD, 70, "BL2845: threshold must be 70 per spec");
    }

    #[test]
    fn bl2845_impact_bar_height_is_6px() {
        assert_eq!(IMPACT_BAR_HEIGHT_PX, 6, "BL2845: bar height must be 6 px per spec");
    }

    #[test]
    fn bl2845_app_icon_size_is_24px() {
        assert_eq!(APP_ICON_SIZE_PX, 24, "BL2845: icon size must be 24×24 px per spec");
    }

    #[test]
    fn bl2845_zero_metrics_produce_zero_score() {
        let detail = AppEnergyDetail::default();
        assert_eq!(compute_score(&detail), 0, "BL2845: zero metrics must yield score 0");
    }

    #[test]
    fn bl2845_max_metrics_produce_score_100() {
        let detail = AppEnergyDetail {
            cpu_time_secs: 3600.0 * 24.0,
            wake_locks: 1000,
            network_bytes: 10 * 1024 * 1024 * 1024,
            gpu_time_secs: 3600.0 * 24.0,
        };
        assert_eq!(compute_score(&detail), 100, "BL2845: max metrics must yield score 100");
    }

    #[test]
    fn bl2845_score_clamped_to_100_for_over_max() {
        let detail = AppEnergyDetail {
            cpu_time_secs: 3600.0 * 48.0, // 2× max
            wake_locks: 5000,
            network_bytes: 100 * 1024 * 1024 * 1024,
            gpu_time_secs: 3600.0 * 48.0,
        };
        assert_eq!(compute_score(&detail), 100, "BL2845: score must clamp at 100");
    }

    #[test]
    fn bl2845_cpu_weight_dominates_score() {
        // Only CPU at 50% of max → should contribute 0.40 * 50 = 20
        let detail = AppEnergyDetail {
            cpu_time_secs: 3600.0 * 12.0, // 50% of 24h
            ..Default::default()
        };
        let score = compute_score(&detail);
        assert_eq!(score, 20, "BL2845: CPU-only at 50% must yield score 20 (0.40 × 50)");
    }

    #[test]
    fn bl2845_is_high_impact_true_above_threshold() {
        let entry = AppEnergyEntry {
            app_id: "browser".into(),
            app_name: "Browser".into(),
            score: 85,
            detail: AppEnergyDetail::default(),
        };
        assert!(entry.is_high_impact(), "BL2845: score 85 must be high impact");
        assert_eq!(entry.warning_tooltip(), Some("High energy usage"));
    }

    #[test]
    fn bl2845_is_high_impact_false_at_or_below_threshold() {
        let entry = AppEnergyEntry {
            app_id: "editor".into(),
            app_name: "Editor".into(),
            score: 70,
            detail: AppEnergyDetail::default(),
        };
        assert!(!entry.is_high_impact(), "BL2845: score 70 must NOT be high impact (spec says >70)");
        assert_eq!(entry.warning_tooltip(), None);
    }

    #[test]
    fn bl2845_is_high_impact_false_below_threshold() {
        let entry = AppEnergyEntry {
            app_id: "calc".into(),
            app_name: "Calculator".into(),
            score: 15,
            detail: AppEnergyDetail::default(),
        };
        assert!(!entry.is_high_impact());
        assert_eq!(entry.warning_tooltip(), None);
    }

    #[test]
    fn bl2845_sort_by_impact_orders_descending() {
        let mut entries = vec![
            AppEnergyEntry { app_id: "a".into(), app_name: "A".into(), score: 30, detail: AppEnergyDetail::default() },
            AppEnergyEntry { app_id: "b".into(), app_name: "B".into(), score: 90, detail: AppEnergyDetail::default() },
            AppEnergyEntry { app_id: "c".into(), app_name: "C".into(), score: 60, detail: AppEnergyDetail::default() },
        ];
        sort_by_impact(&mut entries);
        assert_eq!(entries[0].score, 90, "BL2845: highest score must be first");
        assert_eq!(entries[1].score, 60);
        assert_eq!(entries[2].score, 30, "BL2845: lowest score must be last");
    }

    #[test]
    fn bl2845_sort_preserves_equal_scores() {
        let mut entries = vec![
            AppEnergyEntry { app_id: "x".into(), app_name: "X".into(), score: 50, detail: AppEnergyDetail::default() },
            AppEnergyEntry { app_id: "y".into(), app_name: "Y".into(), score: 50, detail: AppEnergyDetail::default() },
        ];
        sort_by_impact(&mut entries);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].score, 50);
        assert_eq!(entries[1].score, 50);
    }

    #[test]
    fn bl2845_default_detail_has_zero_values() {
        let d = AppEnergyDetail::default();
        assert_eq!(d.cpu_time_secs, 0.0);
        assert_eq!(d.wake_locks, 0);
        assert_eq!(d.network_bytes, 0);
        assert_eq!(d.gpu_time_secs, 0.0);
    }

    #[test]
    fn bl2845_warning_tooltip_text_matches_spec() {
        let entry = AppEnergyEntry {
            app_id: "heavy".into(),
            app_name: "Heavy App".into(),
            score: 100,
            detail: AppEnergyDetail::default(),
        };
        assert_eq!(
            entry.warning_tooltip().unwrap(),
            "High energy usage",
            "BL2845: tooltip must match spec exactly"
        );
    }
}