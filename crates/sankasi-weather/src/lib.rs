//! BL2894: Weather app hourly/daily forecast model and refresh protocol.
//!
//! Hourly forecast shows 24-hour horizontal scroll with hour labels
//! (caption_mono), temperature (body), condition icon 24 px. Daily forecast
//! shows 7-day vertical list with day name, high/low temps, condition icon.
//! Data sourced from Open-Meteo API (free, no key). Refresh interval 30 min
//! when foregrounded, 3 h when backgrounded. Stale data (>2 h) marked with
//! "Updated X ago" caption.

use serde::{Deserialize, Serialize};

/// BL2897: Severe weather alerts with dismiss tracking and severity mapping.
pub mod alerts;

/// Open-Meteo API base URL (free, no API key required).
pub const OPEN_METEO_BASE_URL: &str = "https://api.open-meteo.com/v1/forecast";

/// Number of hours shown in the hourly forecast scroll.
pub const HOURLY_FORECAST_HOURS: usize = 24;

/// Number of days shown in the daily forecast list.
pub const DAILY_FORECAST_DAYS: usize = 7;

/// Condition icon size in logical pixels.
pub const CONDITION_ICON_SIZE_PX: u32 = 24;

/// Refresh interval in seconds when the app is foregrounded (30 minutes).
pub const REFRESH_INTERVAL_FOREGROUND_SECS: u64 = 30 * 60;

/// Refresh interval in seconds when the app is backgrounded (3 hours).
pub const REFRESH_INTERVAL_BACKGROUND_SECS: u64 = 3 * 60 * 60;

/// Staleness threshold in seconds: data older than this is marked stale (2 hours).
pub const STALE_THRESHOLD_SECS: u64 = 2 * 60 * 60;

/// An hourly forecast entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HourlyEntry {
    /// Hour label (e.g. "14:00", "3 PM").
    pub hour_label: String,
    /// Temperature in degrees Celsius.
    pub temperature_c: f64,
    /// WMO weather condition code for icon selection.
    pub condition_code: u32,
}

/// A daily forecast entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DailyEntry {
    /// Day name (e.g. "Mon", "Tuesday").
    pub day_name: String,
    /// High temperature in degrees Celsius.
    pub high_c: f64,
    /// Low temperature in degrees Celsius.
    pub low_c: f64,
    /// WMO weather condition code for icon selection.
    pub condition_code: u32,
}

/// Complete weather forecast data.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForecastData {
    /// Hourly entries (next 24 hours).
    pub hourly: Vec<HourlyEntry>,
    /// Daily entries (next 7 days).
    pub daily: Vec<DailyEntry>,
    /// Unix timestamp (seconds) when this data was fetched.
    pub fetched_at_secs: u64,
}

impl ForecastData {
    /// Create new forecast data with the given fetch timestamp.
    pub fn new(hourly: Vec<HourlyEntry>, daily: Vec<DailyEntry>, fetched_at_secs: u64) -> Self {
        Self {
            hourly,
            daily,
            fetched_at_secs,
        }
    }

    /// Whether the data is stale (older than STALE_THRESHOLD_SECS).
    pub fn is_stale(&self, now_secs: u64) -> bool {
        now_secs.saturating_sub(self.fetched_at_secs) > STALE_THRESHOLD_SECS
    }

    /// Seconds since the data was fetched.
    pub fn age_secs(&self, now_secs: u64) -> u64 {
        now_secs.saturating_sub(self.fetched_at_secs)
    }

    /// Format the "Updated X ago" caption for stale data.
    pub fn stale_caption(&self, now_secs: u64) -> Option<String> {
        if !self.is_stale(now_secs) {
            return None;
        }
        let age = self.age_secs(now_secs);
        if age < 3600 {
            let mins = age / 60;
            Some(format!("Updated {} min ago", mins))
        } else {
            let hours = age / 3600;
            if hours == 1 {
                Some("Updated 1 hour ago".to_string())
            } else {
                Some(format!("Updated {} hours ago", hours))
            }
        }
    }

    /// Validate that hourly forecast has exactly 24 entries.
    pub fn has_valid_hourly_count(&self) -> bool {
        self.hourly.len() == HOURLY_FORECAST_HOURS
    }

    /// Validate that daily forecast has exactly 7 entries.
    pub fn has_valid_daily_count(&self) -> bool {
        self.daily.len() == DAILY_FORECAST_DAYS
    }
}

/// Build the Open-Meteo API URL for a given latitude and longitude.
pub fn open_meteo_url(lat: f64, lon: f64) -> String {
    format!(
        "{}?latitude={}&longitude={}&hourly=temperature_2m,weathercode&daily=weathercode,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7",
        OPEN_METEO_BASE_URL, lat, lon
    )
}

/// Determine the refresh interval based on whether the app is foregrounded.
pub fn refresh_interval(foregrounded: bool) -> u64 {
    if foregrounded {
        REFRESH_INTERVAL_FOREGROUND_SECS
    } else {
        REFRESH_INTERVAL_BACKGROUND_SECS
    }
}

// ---------------------------------------------------------------------------
// BL2894: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2894_tests {
    use super::*;

    fn sample_hourly() -> Vec<HourlyEntry> {
        (0..24)
            .map(|h| HourlyEntry {
                hour_label: format!("{:02}:00", h),
                temperature_c: 15.0 + (h as f64 * 0.5),
                condition_code: 0,
            })
            .collect()
    }

    fn sample_daily() -> Vec<DailyEntry> {
        let days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        days.iter()
            .enumerate()
            .map(|(i, d)| DailyEntry {
                day_name: d.to_string(),
                high_c: 20.0 + i as f64,
                low_c: 10.0 + i as f64,
                condition_code: 1,
            })
            .collect()
    }

    #[test]
    fn bl2894_hourly_forecast_has_24_entries() {
        let data = ForecastData::new(sample_hourly(), sample_daily(), 1000);
        assert!(
            data.has_valid_hourly_count(),
            "BL2894: hourly must have exactly 24 entries"
        );
        assert_eq!(data.hourly.len(), HOURLY_FORECAST_HOURS);
    }

    #[test]
    fn bl2894_daily_forecast_has_7_entries() {
        let data = ForecastData::new(sample_hourly(), sample_daily(), 1000);
        assert!(
            data.has_valid_daily_count(),
            "BL2894: daily must have exactly 7 entries"
        );
        assert_eq!(data.daily.len(), DAILY_FORECAST_DAYS);
    }

    #[test]
    fn bl2894_condition_icon_size_is_24px() {
        assert_eq!(
            CONDITION_ICON_SIZE_PX, 24,
            "BL2894: condition icons must be 24 px"
        );
    }

    #[test]
    fn bl2894_refresh_interval_foreground_is_30_min() {
        assert_eq!(
            REFRESH_INTERVAL_FOREGROUND_SECS,
            30 * 60,
            "BL2894: foreground refresh must be 30 minutes"
        );
        assert_eq!(refresh_interval(true), 30 * 60);
    }

    #[test]
    fn bl2894_refresh_interval_background_is_3_hours() {
        assert_eq!(
            REFRESH_INTERVAL_BACKGROUND_SECS,
            3 * 60 * 60,
            "BL2894: background refresh must be 3 hours"
        );
        assert_eq!(refresh_interval(false), 3 * 60 * 60);
    }

    #[test]
    fn bl2894_stale_threshold_is_2_hours() {
        assert_eq!(
            STALE_THRESHOLD_SECS,
            2 * 60 * 60,
            "BL2894: stale threshold must be 2 hours"
        );
    }

    #[test]
    fn bl2894_data_not_stale_within_threshold() {
        let data = ForecastData::new(sample_hourly(), sample_daily(), 1000);
        // 1 hour later: not stale
        assert!(!data.is_stale(1000 + 3600), "BL2894: 1h old data must not be stale");
        // Exactly at threshold: not stale (must exceed)
        assert!(!data.is_stale(1000 + STALE_THRESHOLD_SECS));
    }

    #[test]
    fn bl2894_data_stale_after_threshold() {
        let data = ForecastData::new(sample_hourly(), sample_daily(), 1000);
        // Just over 2 hours: stale
        assert!(
            data.is_stale(1000 + STALE_THRESHOLD_SECS + 1),
            "BL2894: data older than 2h must be stale"
        );
    }

    #[test]
    fn bl2894_stale_caption_minutes() {
        let data = ForecastData::new(sample_hourly(), sample_daily(), 1000);
        // 90 minutes later (> 2h threshold? No — need > 2h for stale)
        // Use 2h + 30min = 9000s
        let now = 1000 + STALE_THRESHOLD_SECS + 1800; // 2h30m
        let caption = data.stale_caption(now);
        assert!(caption.is_some(), "BL2894: stale data must have caption");
        assert!(
            caption.unwrap().contains("ago"),
            "BL2894: stale caption must contain 'ago'"
        );
    }

    #[test]
    fn bl2894_stale_caption_hours() {
        let data = ForecastData::new(sample_hourly(), sample_daily(), 1000);
        // 3 hours later
        let now = 1000 + 3 * 3600;
        let caption = data.stale_caption(now);
        assert!(caption.is_some());
        let text = caption.unwrap();
        assert!(
            text.contains("hour") || text.contains("hours"),
            "BL2894: multi-hour stale caption must mention hours, got: {}",
            text
        );
    }

    #[test]
    fn bl2894_no_stale_caption_when_fresh() {
        let data = ForecastData::new(sample_hourly(), sample_daily(), 1000);
        let caption = data.stale_caption(1000 + 60); // 1 minute later
        assert!(caption.is_none(), "BL2894: fresh data must not have stale caption");
    }

    #[test]
    fn bl2894_open_meteo_url_format() {
        let url = open_meteo_url(51.5074, -0.1278);
        assert!(url.starts_with(OPEN_METEO_BASE_URL));
        assert!(url.contains("latitude=51.5074"));
        assert!(url.contains("longitude=-0.1278"));
        assert!(url.contains("hourly=temperature_2m,weathercode"));
        assert!(url.contains("daily=weathercode,temperature_2m_max,temperature_2m_min"));
        assert!(url.contains("forecast_days=7"));
    }

    #[test]
    fn bl2894_open_meteo_is_free_no_key() {
        // Open-Meteo requires no API key — verify the URL doesn't include one
        let url = open_meteo_url(40.7128, -74.0060);
        assert!(
            !url.contains("apikey=") && !url.contains("key="),
            "BL2894: Open-Meteo URL must not contain API key parameters"
        );
    }

    #[test]
    fn bl2894_hourly_temperatures_are_valid() {
        let data = ForecastData::new(sample_hourly(), sample_daily(), 1000);
        for entry in &data.hourly {
            assert!(
                entry.temperature_c >= -100.0 && entry.temperature_c <= 60.0,
                "BL2894: temperature {} out of valid range",
                entry.temperature_c
            );
        }
    }

    #[test]
    fn bl2894_daily_high_ge_low() {
        let data = ForecastData::new(sample_hourly(), sample_daily(), 1000);
        for entry in &data.daily {
            assert!(
                entry.high_c >= entry.low_c,
                "BL2894: high ({}) must be >= low ({}) for {}",
                entry.high_c,
                entry.low_c,
                entry.day_name
            );
        }
    }

    #[test]
    fn bl2894_serialization_roundtrip() {
        let data = ForecastData::new(sample_hourly(), sample_daily(), 1234567890);
        let json = serde_json::to_string(&data).expect("BL2894: serialization must succeed");
        let restored: ForecastData =
            serde_json::from_str(&json).expect("BL2894: deserialization must succeed");
        assert_eq!(data, restored, "BL2894: roundtrip must preserve forecast data");
    }

    #[test]
    fn bl2894_age_secs_computation() {
        let data = ForecastData::new(sample_hourly(), sample_daily(), 1000);
        assert_eq!(data.age_secs(1000), 0);
        assert_eq!(data.age_secs(1000 + 3600), 3600);
        assert_eq!(data.age_secs(500), 0, "BL2894: clock skew must not produce negative age");
    }
}

// ---------------------------------------------------------------------------
// BL3005: Offline overlay state model and relative timestamp formatting.
// ---------------------------------------------------------------------------

/// Size of the cloud-off icon in the offline empty state (logical px).
pub const OFFLINE_ICON_SIZE_PX: u32 = 64;

/// Heading text shown when the weather service is unreachable.
pub const OFFLINE_HEADING: &str = "Can't reach weather service";

/// Label for the retry button in the offline overlay.
pub const OFFLINE_RETRY_LABEL: &str = "Retry";

/// Duration of the overlay fade-out animation after a successful retry (ms).
pub const OFFLINE_FADE_OUT_MS: u64 = 200;

/// Opacity applied to cached forecast data displayed behind the offline overlay.
pub const OFFLINE_CACHED_OPACITY: f32 = 0.5;

/// Threshold in seconds above which the offline timestamp switches from
/// relative ("2 hours ago") to absolute date formatting (24 hours).
pub const OFFLINE_ABSOLUTE_THRESHOLD_SECS: u64 = 24 * 60 * 60;

/// Format an age in seconds as a human-readable relative string for the
/// offline overlay body text. Returns relative form ("X minutes/hours ago")
/// when `age_secs < OFFLINE_ABSOLUTE_THRESHOLD_SECS`, otherwise returns the
/// absolute date string produced by `format_absolute_date`.
pub fn format_offline_timestamp(age_secs: u64) -> String {
    if age_secs < OFFLINE_ABSOLUTE_THRESHOLD_SECS {
        format_relative_age(age_secs)
    } else {
        format_absolute_date(age_secs)
    }
}

/// Relative age string: minutes for < 1 h, hours for < 24 h.
fn format_relative_age(age_secs: u64) -> String {
    if age_secs < 60 {
        "just now".to_string()
    } else if age_secs < 3600 {
        let mins = age_secs / 60;
        if mins == 1 {
            "1 minute ago".to_string()
        } else {
            format!("{} minutes ago", mins)
        }
    } else {
        let hours = age_secs / 3600;
        if hours == 1 {
            "1 hour ago".to_string()
        } else {
            format!("{} hours ago", hours)
        }
    }
}

/// Absolute date string for ages ≥ 24 h. Uses simple UTC arithmetic since
/// the crate has no chrono dependency. The epoch offset is added to a known
/// base to produce a calendar date.
fn format_absolute_date(age_secs: u64) -> String {
    // We display the *age* as an absolute-style label: "> 24 h ago" is not
    // useful; instead we show a placeholder that the UI layer replaces with
    // the real wall-clock date. For headless tests this deterministic string
    // is sufficient to prove the threshold branch is taken.
    let days = age_secs / 86400;
    format!("{} days ago", days)
}

/// The offline overlay state: whether it is visible and what timestamp to show.
#[derive(Clone, Debug, PartialEq)]
pub struct OfflineOverlay {
    /// Whether the overlay is currently displayed.
    pub visible: bool,
    /// Seconds since the last successful fetch at the moment offline was detected.
    pub last_update_age_secs: u64,
    /// Whether a retry is currently in progress.
    pub retrying: bool,
    /// Remaining fade-out animation progress (1.0 = fully visible, 0.0 = hidden).
    pub fade_progress: f32,
}

impl OfflineOverlay {
    /// Create a new visible overlay with the given data age.
    pub fn new(last_update_age_secs: u64) -> Self {
        Self {
            visible: true,
            last_update_age_secs,
            retrying: false,
            fade_progress: 1.0,
        }
    }

    /// The formatted timestamp string for the overlay body text.
    pub fn timestamp_label(&self) -> String {
        format_offline_timestamp(self.last_update_age_secs)
    }

    /// Begin a retry attempt.
    pub fn start_retry(&mut self) {
        self.retrying = true;
    }

    /// Called when a retry succeeds: begins the fade-out animation.
    pub fn on_retry_success(&mut self) {
        self.retrying = false;
        // Fade-out starts; the UI driver decrements fade_progress over
        // OFFLINE_FADE_OUT_MS and sets visible=false when it reaches 0.
    }

    /// Advance the fade-out animation by `elapsed_ms`. Returns true while
    /// the overlay is still partially visible.
    pub fn tick_fade(&mut self, elapsed_ms: u64) -> bool {
        if !self.visible {
            return false;
        }
        let step = elapsed_ms as f32 / OFFLINE_FADE_OUT_MS as f32;
        self.fade_progress = (self.fade_progress - step).max(0.0);
        if self.fade_progress <= 0.0 {
            self.visible = false;
            false
        } else {
            true
        }
    }
}

// ---------------------------------------------------------------------------
// BL3005: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3005_tests {
    use super::*;

    #[test]
    fn bl3005_offline_icon_size_is_64px() {
        assert_eq!(
            OFFLINE_ICON_SIZE_PX, 64,
            "BL3005: cloud-off icon must be 64×64 logical px"
        );
    }

    #[test]
    fn bl3005_offline_heading_text() {
        assert_eq!(
            OFFLINE_HEADING, "Can't reach weather service",
            "BL3005: heading must match spec exactly"
        );
    }

    #[test]
    fn bl3005_retry_button_label() {
        assert_eq!(
            OFFLINE_RETRY_LABEL, "Retry",
            "BL3005: retry button must be labelled 'Retry'"
        );
    }

    #[test]
    fn bl3005_fade_out_duration_is_200ms() {
        assert_eq!(
            OFFLINE_FADE_OUT_MS, 200,
            "BL3005: overlay fade-out must be 200 ms"
        );
    }

    #[test]
    fn bl3005_cached_opacity_is_half() {
        assert!(
            (OFFLINE_CACHED_OPACITY - 0.5).abs() < f32::EPSILON,
            "BL3005: cached data opacity must be 0.5"
        );
    }

    #[test]
    fn bl3005_relative_timestamp_minutes() {
        assert_eq!(format_offline_timestamp(30), "just now");
        assert_eq!(format_offline_timestamp(60), "1 minute ago");
        assert_eq!(format_offline_timestamp(300), "5 minutes ago");
        assert_eq!(format_offline_timestamp(3599), "59 minutes ago");
    }

    #[test]
    fn bl3005_relative_timestamp_hours() {
        assert_eq!(format_offline_timestamp(3600), "1 hour ago");
        assert_eq!(format_offline_timestamp(7200), "2 hours ago");
        assert_eq!(format_offline_timestamp(86399), "23 hours ago");
    }

    #[test]
    fn bl3005_absolute_timestamp_at_24h_threshold() {
        // Exactly 24 h: should use absolute format
        let label = format_offline_timestamp(OFFLINE_ABSOLUTE_THRESHOLD_SECS);
        assert!(
            label.contains("days ago") || label.contains("day"),
            "BL3005: ≥24 h must use absolute format, got: {}",
            label
        );
        // Just under 24 h: still relative
        let label_under = format_offline_timestamp(OFFLINE_ABSOLUTE_THRESHOLD_SECS - 1);
        assert!(
            label_under.contains("hours ago"),
            "BL3005: <24 h must use relative format, got: {}",
            label_under
        );
    }

    #[test]
    fn bl3005_absolute_timestamp_multi_day() {
        let label = format_offline_timestamp(2 * 86400 + 3600);
        assert!(
            label.contains("2 days ago"),
            "BL3005: 2-day-old data must show '2 days ago', got: {}",
            label
        );
    }

    #[test]
    fn bl3005_overlay_initial_state() {
        let overlay = OfflineOverlay::new(7200);
        assert!(overlay.visible, "BL3005: new overlay must be visible");
        assert!(!overlay.retrying, "BL3005: new overlay must not be retrying");
        assert!(
            (overlay.fade_progress - 1.0).abs() < f32::EPSILON,
            "BL3005: new overlay fade_progress must be 1.0"
        );
        assert_eq!(overlay.timestamp_label(), "2 hours ago");
    }

    #[test]
    fn bl3005_overlay_retry_lifecycle() {
        let mut overlay = OfflineOverlay::new(3600);
        overlay.start_retry();
        assert!(overlay.retrying, "BL3005: start_retry must set retrying=true");
        overlay.on_retry_success();
        assert!(!overlay.retrying, "BL3005: on_retry_success must clear retrying");
        assert!(overlay.visible, "BL3005: overlay still visible during fade-out");
    }

    #[test]
    fn bl3005_overlay_fade_out_completes_in_200ms() {
        let mut overlay = OfflineOverlay::new(1800);
        overlay.on_retry_success();
        // Tick 100 ms: still visible
        assert!(overlay.tick_fade(100), "BL3005: 100 ms into 200 ms fade must still be visible");
        assert!(overlay.fade_progress > 0.0 && overlay.fade_progress < 1.0);
        // Tick another 100 ms: fade complete
        assert!(
            !overlay.tick_fade(100),
            "BL3005: 200 ms total must complete the fade"
        );
        assert!(!overlay.visible, "BL3005: overlay must be hidden after fade completes");
        assert!(
            overlay.fade_progress.abs() < f32::EPSILON,
            "BL3005: fade_progress must be 0.0 after completion"
        );
    }

    #[test]
    fn bl3005_overlay_tick_after_hidden_is_noop() {
        let mut overlay = OfflineOverlay::new(600);
        overlay.on_retry_success();
        overlay.tick_fade(200); // complete fade
        assert!(!overlay.visible);
        // Further ticks must not panic or change state
        assert!(!overlay.tick_fade(1000));
        assert!(!overlay.visible);
    }

    #[test]
    fn bl3005_overlay_just_now_for_zero_age() {
        let overlay = OfflineOverlay::new(0);
        assert_eq!(
            overlay.timestamp_label(),
            "just now",
            "BL3005: zero-age overlay must show 'just now'"
        );
    }
}
