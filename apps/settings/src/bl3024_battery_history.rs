//! BL3024: Battery pane level and charge history model.
//!
//! Reads UPower DisplayDevice for percentage, time-to-empty/full, and charge
//! history (last 24 h). Graph renders with crisp line token (#60A5FA, 2 px).
//! Low battery (<20%) shows a warning amber badge.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Number of hourly data points in the 24-hour charge history graph.
pub const HISTORY_DATA_POINTS: usize = 24;

/// Duration covered by the charge history graph (hours).
pub const HISTORY_HOURS: u64 = 24;

/// Seconds per hour — used to space samples evenly across the history window.
pub const SECS_PER_HOUR: u64 = 3600;

/// Graph line colour token: #60A5FA (crisp blue).
pub const GRAPH_LINE_COLOUR: &str = "#60A5FA";

/// Graph line width in logical pixels.
pub const GRAPH_LINE_WIDTH_PX: u32 = 2;

/// Low battery threshold percentage (exclusive upper bound).
pub const LOW_BATTERY_THRESHOLD: u8 = 20;

/// Amber badge colour token for low battery warning.
pub const AMBER_BADGE_COLOUR: &str = "#F59E0B";

/// UPower D-Bus object path for the composite DisplayDevice.
pub const UPOWER_DISPLAY_DEVICE_PATH: &str =
    "/org/freedesktop/UPower/devices/DisplayDevice";

// ---------------------------------------------------------------------------
// Battery display state
// ---------------------------------------------------------------------------

/// Parsed battery display state from UPower DisplayDevice.
#[derive(Clone, Debug, PartialEq)]
pub struct BatteryDisplay {
    /// Charge percentage 0–100.
    pub percent: f64,
    /// Whether the device is currently charging.
    pub charging: bool,
    /// Estimated time remaining in seconds (None when fully charged or unknown).
    pub time_remaining_secs: Option<u64>,
}

impl BatteryDisplay {
    /// Whether the battery is in the low-battery warning zone.
    pub fn is_low(&self) -> bool {
        !self.charging && self.percent < LOW_BATTERY_THRESHOLD as f64
    }

    /// Format the time remaining as a human-readable string.
    pub fn time_remaining_display(&self) -> String {
        match self.time_remaining_secs {
            Some(secs) if secs > 0 => {
                let hours = secs / 3600;
                let minutes = (secs % 3600) / 60;
                if hours > 0 {
                    format!("{}h {}m", hours, minutes)
                } else {
                    format!("{}m", minutes)
                }
            }
            _ => "-".to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Charge history graph model
// ---------------------------------------------------------------------------

/// A single point on the charge history graph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphPoint {
    /// Hours ago (0 = now, 23 = oldest).
    pub hours_ago: u32,
    /// Charge percentage 0–100.
    pub percent: f64,
}

/// Generate evenly spaced graph points from raw history samples.
///
/// Expects exactly `HISTORY_DATA_POINTS` entries spanning `HISTORY_HOURS`.
/// If fewer samples are provided, the missing older slots are filled with
/// the oldest available value (flat-line extrapolation).
pub fn build_graph_points(samples: &[f64]) -> Vec<GraphPoint> {
    let mut points = Vec::with_capacity(HISTORY_DATA_POINTS);
    let n = samples.len();
    for i in 0..HISTORY_DATA_POINTS {
        // `samples` run oldest first; hours_ago 0 is the newest sample, and the hours older than the history there is flat-line from the oldest
        // (the code aligned a short history to the OLD end, so the newest hours showed the oldest value)
        let percent = if i < n {
            samples[n - 1 - i]
        } else if n > 0 {
            samples[0] // flat-line from oldest available
        } else {
            0.0
        };
        points.push(GraphPoint {
            hours_ago: i as u32,
            percent: percent.clamp(0.0, 100.0),
        });
    }
    points
}

/// Validate that a set of graph points has the expected count and range.
pub fn validate_graph(points: &[GraphPoint]) -> Result<(), &'static str> {
    if points.len() != HISTORY_DATA_POINTS {
        return Err("graph must have exactly 24 data points");
    }
    for p in points {
        if !(0.0..=100.0).contains(&p.percent) {
            return Err("graph point percent out of range");
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Percentage matching tolerance
// ---------------------------------------------------------------------------

/// Maximum allowed difference between displayed percentage and UPower output.
pub const PERCENT_TOLERANCE: f64 = 1.0;

/// Check whether two percentages match within the tolerance.
pub fn percent_matches(displayed: f64, upower: f64) -> bool {
    (displayed - upower).abs() <= PERCENT_TOLERANCE
}

// ---------------------------------------------------------------------------
// BL3024 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3024_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3024_history_has_24_data_points() {
        assert_eq!(
            HISTORY_DATA_POINTS, 24,
            "BL3024: charge history graph must have 24 data points"
        );
    }

    #[test]
    fn bl3024_history_covers_24_hours() {
        assert_eq!(
            HISTORY_HOURS, 24,
            "BL3024: charge history must cover 24 hours"
        );
    }

    #[test]
    fn bl3024_graph_line_colour_is_token() {
        assert_eq!(
            GRAPH_LINE_COLOUR, "#60A5FA",
            "BL3024: graph line must use crisp blue token #60A5FA"
        );
    }

    #[test]
    fn bl3024_graph_line_width_is_2px() {
        assert_eq!(
            GRAPH_LINE_WIDTH_PX, 2,
            "BL3024: graph line must be 2 px wide"
        );
    }

    #[test]
    fn bl3024_low_battery_threshold_is_20() {
        assert_eq!(
            LOW_BATTERY_THRESHOLD, 20,
            "BL3024: low battery threshold must be 20%"
        );
    }

    // -- BatteryDisplay low badge -----------------------------------------

    #[test]
    fn bl3024_low_battery_at_15_percent() {
        let d = BatteryDisplay {
            percent: 15.0,
            charging: false,
            time_remaining_secs: Some(3600),
        };
        assert!(d.is_low(), "BL3024: 15% on battery must trigger low badge");
    }

    #[test]
    fn bl3024_low_battery_not_triggered_at_20_percent() {
        let d = BatteryDisplay {
            percent: 20.0,
            charging: false,
            time_remaining_secs: Some(7200),
        };
        assert!(
            !d.is_low(),
            "BL3024: 20% must NOT trigger low badge (threshold is exclusive)"
        );
    }

    #[test]
    fn bl3024_low_battery_not_triggered_when_charging() {
        let d = BatteryDisplay {
            percent: 5.0,
            charging: true,
            time_remaining_secs: Some(1800),
        };
        assert!(
            !d.is_low(),
            "BL3024: low badge must not appear while charging"
        );
    }

    #[test]
    fn bl3024_low_battery_at_zero_percent() {
        let d = BatteryDisplay {
            percent: 0.0,
            charging: false,
            time_remaining_secs: Some(0),
        };
        assert!(d.is_low());
    }

    // -- Time remaining display -------------------------------------------

    #[test]
    fn bl3024_time_display_hours_and_minutes() {
        let d = BatteryDisplay {
            percent: 50.0,
            charging: false,
            time_remaining_secs: Some(7380), // 2h 3m
        };
        assert_eq!(d.time_remaining_display(), "2h 3m");
    }

    #[test]
    fn bl3024_time_display_minutes_only() {
        let d = BatteryDisplay {
            percent: 50.0,
            charging: false,
            time_remaining_secs: Some(900), // 15m
        };
        assert_eq!(d.time_remaining_display(), "15m");
    }

    #[test]
    fn bl3024_time_display_dash_when_none() {
        let d = BatteryDisplay {
            percent: 100.0,
            charging: false,
            time_remaining_secs: None,
        };
        assert_eq!(d.time_remaining_display(), "-");
    }

    // -- Graph points generation ------------------------------------------

    #[test]
    fn bl3024_build_graph_from_24_samples() {
        let samples: Vec<f64> = (0..24).map(|i| i as f64 * 4.0).collect();
        let points = build_graph_points(&samples);
        assert_eq!(points.len(), HISTORY_DATA_POINTS);
        assert!(validate_graph(&points).is_ok());
        // Newest point (hours_ago=0) should be last sample.
        assert_eq!(points[0].percent, samples[23]);
        assert_eq!(points[0].hours_ago, 0);
        // Oldest point (hours_ago=23) should be first sample.
        assert_eq!(points[23].percent, samples[0]);
        assert_eq!(points[23].hours_ago, 23);
    }

    #[test]
    fn bl3024_build_graph_from_fewer_samples_extrapolates() {
        let samples = vec![80.0, 75.0, 70.0];
        let points = build_graph_points(&samples);
        assert_eq!(points.len(), HISTORY_DATA_POINTS);
        // Slots beyond available samples should flat-line from oldest.
        for p in &points[3..] {
            assert_eq!(
                p.percent, 80.0,
                "BL3024: missing history slots must flat-line from oldest"
            );
        }
        // and the real samples are the newest hours: hours_ago 0 is the newest sample
        assert_eq!((points[0].percent, points[1].percent, points[2].percent), (70.0, 75.0, 80.0));
    }

    #[test]
    fn bl3024_build_graph_from_empty_samples() {
        let points = build_graph_points(&[]);
        assert_eq!(points.len(), HISTORY_DATA_POINTS);
        for p in &points {
            assert_eq!(p.percent, 0.0);
        }
    }

    #[test]
    fn bl3024_graph_points_clamped_to_0_100() {
        let samples: Vec<f64> = (0..24).map(|_| 150.0).collect();
        let points = build_graph_points(&samples);
        for p in &points {
            assert!(
                p.percent <= 100.0,
                "BL3024: graph percent must be clamped to 100"
            );
        }
    }

    // -- Validation -------------------------------------------------------

    #[test]
    fn bl3024_validate_correct_graph() {
        let samples: Vec<f64> = (0..24).map(|i| i as f64).collect();
        let points = build_graph_points(&samples);
        assert!(validate_graph(&points).is_ok());
    }

    #[test]
    fn bl3024_validate_wrong_count() {
        let points = vec![GraphPoint { hours_ago: 0, percent: 50.0 }];
        assert!(validate_graph(&points).is_err());
    }

    // -- Percentage matching ----------------------------------------------

    #[test]
    fn bl3024_percent_matches_within_tolerance() {
        assert!(percent_matches(85.0, 85.5));
        assert!(percent_matches(85.0, 84.1));
        assert!(percent_matches(85.0, 85.0));
    }

    #[test]
    fn bl3024_percent_does_not_match_outside_tolerance() {
        assert!(!percent_matches(85.0, 86.1));
        assert!(!percent_matches(85.0, 83.9));
    }

    #[test]
    fn bl3024_tolerance_is_1_percent() {
        assert_eq!(
            PERCENT_TOLERANCE, 1.0,
            "BL3024: percentage tolerance must be 1%"
        );
    }

    // -- UPower path constant ---------------------------------------------

    #[test]
    fn bl3024_upower_display_device_path() {
        assert_eq!(
            UPOWER_DISPLAY_DEVICE_PATH,
            "/org/freedesktop/UPower/devices/DisplayDevice",
            "BL3024: must read from UPower DisplayDevice"
        );
    }
}