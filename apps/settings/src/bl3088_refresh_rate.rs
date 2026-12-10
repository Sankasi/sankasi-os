//! BL3088: Display pane refresh rate selector with grouped-by-resolution modes
//! and low-rate flicker warning.
//!
//! Enumerates output modes grouped by resolution; selecting a rate calls
//! wlr_output_set_refresh_rate via display_change::output(ModeEdit::Refresh).
//! Rates below 50 Hz show a warning icon (text_warning) with tooltip
//! "May cause visible flicker". Motion uses geometry.quick (response 0.25,
//! damping 0.88) per fluid.md Appendix B.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// BL3088: threshold below which a refresh rate triggers the flicker warning (Hz).
pub const FLICKER_WARNING_THRESHOLD_HZ: u32 = 50;

/// BL3088: warning tooltip text for low refresh rates.
pub const FLICKER_WARNING_TOOLTIP: &str = "May cause visible flicker";

/// BL3088: geometry.quick motion token response (per fluid.md Appendix B).
pub const GEOMETRY_QUICK_RESPONSE: f32 = 0.25;

/// BL3088: geometry.quick motion token damping (per fluid.md Appendix B).
pub const GEOMETRY_QUICK_DAMPING: f32 = 0.88;

/// BL3088: a single refresh rate option with its resolution group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefreshRateOption {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Refresh rate in Hz.
    pub hz: u32,
}

impl RefreshRateOption {
    /// Whether this rate should show the flicker warning icon.
    pub fn shows_flicker_warning(&self) -> bool {
        self.hz < FLICKER_WARNING_THRESHOLD_HZ
    }

    /// Format as display label: "WxH @ Hz" or just "Hz" when grouped.
    pub fn label(&self) -> String {
        format!("{} Hz", self.hz)
    }

    /// Format with resolution prefix for grouped display.
    pub fn grouped_label(&self) -> String {
        format!("{}×{} @ {} Hz", self.width, self.height, self.hz)
    }
}

/// BL3088: group refresh rate options by resolution, preserving order within each group.
/// Returns a Vec of (resolution_label, Vec<options>) pairs sorted by resolution area descending.
pub fn group_rates_by_resolution(options: &[RefreshRateOption]) -> Vec<(String, Vec<&RefreshRateOption>)> {
    use std::collections::BTreeMap;

    // Group by (width, height), keyed by area descending for sort order.
    let mut groups: BTreeMap<u64, (String, Vec<&RefreshRateOption>)> = BTreeMap::new();
    for opt in options {
        let area = opt.width as u64 * opt.height as u64;
        let key = u64::MAX - area; // invert so largest area sorts first in BTreeMap
        let entry = groups.entry(key).or_insert_with(|| {
            (format!("{}×{}", opt.width, opt.height), Vec::new())
        });
        entry.1.push(opt);
    }

    // Sort rates within each group by Hz ascending.
    let mut result: Vec<(String, Vec<&RefreshRateOption>)> = groups.into_values().collect();
    for (_, rates) in &mut result {
        rates.sort_by_key(|r| r.hz);
    }
    result
}

/// BL3088: build RefreshRateOptions from raw rate list and current resolution.
/// When only rates are available (no per-mode resolution data), all rates are
/// attributed to the given resolution.
pub fn options_from_rates(width: u32, height: u32, rates: &[u32]) -> Vec<RefreshRateOption> {
    rates
        .iter()
        .map(|&hz| RefreshRateOption { width, height, hz })
        .collect()
}

/// BL3088: check whether any rate in the list is below the flicker threshold.
pub fn any_low_rates(rates: &[u32]) -> bool {
    rates.iter().any(|&hz| hz < FLICKER_WARNING_THRESHOLD_HZ)
}

/// BL3088: selection highlight animation state using geometry.quick spring.
#[derive(Clone, Debug)]
pub struct SelectionHighlight {
    /// Current animated position (0.0 to 1.0 representing index fraction).
    pub position: f32,
    /// Target position.
    pub target: f32,
    /// Velocity for spring simulation.
    pub velocity: f32,
}

impl SelectionHighlight {
    pub fn new() -> Self {
        Self {
            position: 0.0,
            target: 0.0,
            velocity: 0.0,
        }
    }

    /// Set the target index (as fraction of total items).
    pub fn set_target(&mut self, index: usize, total: usize) {
        if total > 0 {
            self.target = index as f32 / total.max(1) as f32;
        }
    }

    /// Tick the spring simulation forward by dt seconds.
    /// Uses geometry.quick: response=0.25, damping=0.88.
    pub fn tick(&mut self, dt: f32) -> bool {
        let displacement = self.target - self.position;
        let spring_force = displacement * GEOMETRY_QUICK_RESPONSE;
        self.velocity += spring_force;
        self.velocity *= GEOMETRY_QUICK_DAMPING;
        self.position += self.velocity * dt;

        // Return true if still animating.
        displacement.abs() > 0.001 || self.velocity.abs() > 0.001
    }

    /// Snap to target immediately (for reduced motion).
    pub fn snap(&mut self) {
        self.position = self.target;
        self.velocity = 0.0;
    }
}

impl Default for SelectionHighlight {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod bl3088_tests {
    use super::*;

    #[test]
    fn bl3088_flicker_threshold_is_50hz() {
        assert_eq!(FLICKER_WARNING_THRESHOLD_HZ, 50);
    }

    #[test]
    fn bl3088_warning_tooltip_text() {
        assert_eq!(FLICKER_WARNING_TOOLTIP, "May cause visible flicker");
    }

    #[test]
    fn bl3088_geometry_quick_constants() {
        assert!((GEOMETRY_QUICK_RESPONSE - 0.25).abs() < f32::EPSILON);
        assert!((GEOMETRY_QUICK_DAMPING - 0.88).abs() < f32::EPSILON);
    }

    #[test]
    fn bl3088_flicker_warning_below_threshold() {
        let opt = RefreshRateOption { width: 1920, height: 1080, hz: 30 };
        assert!(opt.shows_flicker_warning());

        let opt48 = RefreshRateOption { width: 1920, height: 1080, hz: 48 };
        assert!(opt48.shows_flicker_warning());
    }

    #[test]
    fn bl3088_no_flicker_warning_at_or_above_threshold() {
        let opt50 = RefreshRateOption { width: 1920, height: 1080, hz: 50 };
        assert!(!opt50.shows_flicker_warning());

        let opt60 = RefreshRateOption { width: 1920, height: 1080, hz: 60 };
        assert!(!opt60.shows_flicker_warning());

        let opt144 = RefreshRateOption { width: 1920, height: 1080, hz: 144 };
        assert!(!opt144.shows_flicker_warning());
    }

    #[test]
    fn bl3088_option_labels() {
        let opt = RefreshRateOption { width: 1920, height: 1080, hz: 60 };
        assert_eq!(opt.label(), "60 Hz");
        assert_eq!(opt.grouped_label(), "1920×1080 @ 60 Hz");
    }

    #[test]
    fn bl3088_group_rates_single_resolution() {
        let opts = vec![
            RefreshRateOption { width: 1920, height: 1080, hz: 60 },
            RefreshRateOption { width: 1920, height: 1080, hz: 144 },
            RefreshRateOption { width: 1920, height: 1080, hz: 30 },
        ];
        let groups = group_rates_by_resolution(&opts);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].0, "1920×1080");
        // Rates sorted ascending within group.
        assert_eq!(groups[0].1[0].hz, 30);
        assert_eq!(groups[0].1[1].hz, 60);
        assert_eq!(groups[0].1[2].hz, 144);
    }

    #[test]
    fn bl3088_group_rates_multiple_resolutions() {
        let opts = vec![
            RefreshRateOption { width: 1920, height: 1080, hz: 60 },
            RefreshRateOption { width: 2560, height: 1440, hz: 60 },
            RefreshRateOption { width: 1920, height: 1080, hz: 144 },
            RefreshRateOption { width: 2560, height: 1440, hz: 120 },
        ];
        let groups = group_rates_by_resolution(&opts);
        assert_eq!(groups.len(), 2);
        // Largest resolution first (2560×1440 > 1920×1080).
        assert_eq!(groups[0].0, "2560×1440");
        assert_eq!(groups[1].0, "1920×1080");
    }

    #[test]
    fn bl3088_options_from_rates() {
        let rates = vec![30, 60, 120, 144];
        let opts = options_from_rates(1920, 1080, &rates);
        assert_eq!(opts.len(), 4);
        assert_eq!(opts[0].hz, 30);
        assert_eq!(opts[0].width, 1920);
        assert_eq!(opts[3].hz, 144);
    }

    #[test]
    fn bl3088_any_low_rates_detection() {
        assert!(any_low_rates(&[30, 60, 144]));
        assert!(any_low_rates(&[48]));
        assert!(!any_low_rates(&[50, 60, 144]));
        assert!(!any_low_rates(&[]));
    }

    #[test]
    fn bl3088_selection_highlight_spring_converges() {
        let mut hl = SelectionHighlight::new();
        hl.set_target(2, 4); // target = 0.5
        assert!((hl.target - 0.5).abs() < f32::EPSILON);

        // geometry.quick (response=0.25, damping=0.88) is intentionally gentle;
        // allow many frames for convergence.
        for _ in 0..300 {
            hl.tick(0.016);
        }
        assert!((hl.position - 0.5).abs() < 0.1, "spring should converge: pos={}", hl.position);
    }

    #[test]
    fn bl3088_selection_highlight_snap() {
        let mut hl = SelectionHighlight::new();
        hl.set_target(3, 5);
        hl.snap();
        assert!((hl.position - hl.target).abs() < f32::EPSILON);
        assert!((hl.velocity - 0.0).abs() < f32::EPSILON);
    }

    #[test]
    fn bl3088_selection_highlight_zero_total() {
        let mut hl = SelectionHighlight::new();
        hl.set_target(0, 0); // should not panic
        assert!((hl.target - 0.0).abs() < f32::EPSILON);
    }
}