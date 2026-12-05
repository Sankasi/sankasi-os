//! BL2897: Severe weather alerts from Open-Meteo alerts endpoint.
//!
//! Alerts shown as top banner (accent_warning background, white text) with
//! headline, severity, expiry time. Tapping expands detail panel 300 px with
//! description and source link. Multiple alerts stacked vertically. Dismissed
//! alerts do not reappear unless reissued. Alert polling shares refresh
//! interval with forecast.

use serde::{Deserialize, Serialize};

/// Detail panel height in logical pixels when expanded.
pub const ALERT_DETAIL_PANEL_HEIGHT_PX: u32 = 300;

/// Alert severity levels matching Open-Meteo classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertSeverity {
    /// Minor advisory — informational.
    Advisory,
    /// Watch — conditions favourable for severe weather.
    Watch,
    /// Warning — severe weather occurring or imminent.
    Warning,
}

impl AlertSeverity {
    /// Parse from string (case-insensitive). Defaults to Warning for unknown values.
    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "advisory" | "minor" => AlertSeverity::Advisory,
            "watch" => AlertSeverity::Watch,
            _ => AlertSeverity::Warning,
        }
    }

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            AlertSeverity::Advisory => "Advisory",
            AlertSeverity::Watch => "Watch",
            AlertSeverity::Warning => "Warning",
        }
    }

    /// Theme token name for the severity colour.
    /// Banner uses accent_warning background with white text per spec.
    pub fn theme_token(self) -> &'static str {
        match self {
            AlertSeverity::Advisory => "accent_info",
            AlertSeverity::Watch => "accent_caution",
            AlertSeverity::Warning => "accent_warning",
        }
    }
}

/// A single weather alert from the Open-Meteo alerts endpoint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeatherAlert {
    /// Unique alert identifier (used for dismiss tracking).
    pub id: String,
    /// Short headline (e.g. "Severe Thunderstorm Warning").
    pub headline: String,
    /// Severity level.
    pub severity: AlertSeverity,
    /// Detailed description of the alert.
    pub description: String,
    /// Unix timestamp (seconds) when the alert expires.
    pub expires_at_secs: u64,
    /// Source URL for more information.
    pub source_url: String,
}

impl WeatherAlert {
    /// Whether this alert has expired relative to `now_secs`.
    pub fn is_expired(&self, now_secs: u64) -> bool {
        now_secs >= self.expires_at_secs
    }

    /// Format the expiry time as a human-readable relative string.
    pub fn expiry_label(&self, now_secs: u64) -> String {
        if self.is_expired(now_secs) {
            return "Expired".to_string();
        }
        let remaining = self.expires_at_secs.saturating_sub(now_secs);
        if remaining < 3600 {
            let mins = (remaining / 60).max(1);
            format!("Expires in {} min", mins)
        } else {
            let hours = remaining / 3600;
            if hours == 1 {
                "Expires in 1 hour".to_string()
            } else {
                format!("Expires in {} hours", hours)
            }
        }
    }
}

/// Manages active and dismissed alerts. Dismissed alert IDs are tracked so
/// they do not reappear unless reissued (new ID or re-poll with same ID after
/// explicit clear).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AlertManager {
    /// Currently active alerts (not expired, not dismissed).
    pub active: Vec<WeatherAlert>,
    /// IDs of dismissed alerts that should not reappear.
    pub dismissed_ids: Vec<String>,
}

impl AlertManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Update alerts from a fresh poll. Filters out expired and previously
    /// dismissed alerts. Only alerts with new IDs appear after dismissal.
    pub fn update(&mut self, alerts: Vec<WeatherAlert>, now_secs: u64) {
        self.active = alerts
            .into_iter()
            .filter(|a| !a.is_expired(now_secs))
            .filter(|a| !self.dismissed_ids.contains(&a.id))
            .collect();
    }

    /// Dismiss an alert by ID. It will not reappear unless reissued with a
    /// different ID or the dismissed list is cleared.
    pub fn dismiss(&mut self, alert_id: &str) {
        self.active.retain(|a| a.id != alert_id);
        if !self.dismissed_ids.contains(&alert_id.to_string()) {
            self.dismissed_ids.push(alert_id.to_string());
        }
    }

    /// Clear all dismissed IDs, allowing previously dismissed alerts to
    /// reappear on next poll.
    pub fn clear_dismissed(&mut self) {
        self.dismissed_ids.clear();
    }

    /// Number of currently active (visible) alerts.
    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    /// Whether there are any active alerts to display.
    pub fn has_active(&self) -> bool {
        !self.active.is_empty()
    }

    /// Get active alerts sorted by severity (Warning first, then Watch, then Advisory).
    pub fn active_sorted(&self) -> Vec<&WeatherAlert> {
        let mut sorted: Vec<&WeatherAlert> = self.active.iter().collect();
        sorted.sort_by_key(|a| match a.severity {
            AlertSeverity::Warning => 0,
            AlertSeverity::Watch => 1,
            AlertSeverity::Advisory => 2,
        });
        sorted
    }
}

/// Build the Open-Meteo alerts API URL for a given latitude and longitude.
pub fn open_meteo_alerts_url(lat: f64, lon: f64) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&hourly=&daily=&timezone=auto&alert_type=all",
        lat, lon
    )
}

// ---------------------------------------------------------------------------
// BL2897: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2897_tests {
    use super::*;

    fn sample_alert(id: &str, severity: AlertSeverity, expires_offset: u64) -> WeatherAlert {
        WeatherAlert {
            id: id.to_string(),
            headline: format!("{} Alert", severity.label()),
            severity,
            description: format!("Detailed description for {}", id),
            expires_at_secs: 1000 + expires_offset,
            source_url: format!("https://example.com/alerts/{}", id),
        }
    }

    #[test]
    fn bl2897_detail_panel_height_is_300px() {
        assert_eq!(
            ALERT_DETAIL_PANEL_HEIGHT_PX, 300,
            "BL2897: detail panel must be 300 px"
        );
    }

    #[test]
    fn bl2897_severity_labels_are_correct() {
        assert_eq!(AlertSeverity::Advisory.label(), "Advisory");
        assert_eq!(AlertSeverity::Watch.label(), "Watch");
        assert_eq!(AlertSeverity::Warning.label(), "Warning");
    }

    #[test]
    fn bl2897_severity_theme_tokens() {
        assert_eq!(AlertSeverity::Warning.theme_token(), "accent_warning");
        assert_eq!(AlertSeverity::Watch.theme_token(), "accent_caution");
        assert_eq!(AlertSeverity::Advisory.theme_token(), "accent_info");
    }

    #[test]
    fn bl2897_severity_from_str_loose() {
        assert_eq!(AlertSeverity::from_str_loose("warning"), AlertSeverity::Warning);
        assert_eq!(AlertSeverity::from_str_loose("WATCH"), AlertSeverity::Watch);
        assert_eq!(AlertSeverity::from_str_loose("Advisory"), AlertSeverity::Advisory);
        assert_eq!(AlertSeverity::from_str_loose("minor"), AlertSeverity::Advisory);
        // Unknown defaults to Warning.
        assert_eq!(AlertSeverity::from_str_loose("unknown"), AlertSeverity::Warning);
        assert_eq!(AlertSeverity::from_str_loose(""), AlertSeverity::Warning);
    }

    #[test]
    fn bl2897_alert_not_expired_before_expiry() {
        let alert = sample_alert("a1", AlertSeverity::Warning, 3600);
        assert!(!alert.is_expired(1000), "BL2897: alert must not be expired before expiry time");
        assert!(!alert.is_expired(1000 + 3599));
    }

    #[test]
    fn bl2897_alert_expired_at_and_after_expiry() {
        let alert = sample_alert("a1", AlertSeverity::Warning, 3600);
        assert!(alert.is_expired(1000 + 3600), "BL2897: alert must be expired at expiry time");
        assert!(alert.is_expired(1000 + 7200));
    }

    #[test]
    fn bl2897_expiry_label_minutes() {
        let alert = sample_alert("a1", AlertSeverity::Warning, 1800); // 30 min
        let label = alert.expiry_label(1000);
        assert!(label.contains("min"), "BL2897: short expiry must show minutes, got '{}'", label);
    }

    #[test]
    fn bl2897_expiry_label_hours() {
        let alert = sample_alert("a1", AlertSeverity::Warning, 7200); // 2h
        let label = alert.expiry_label(1000);
        assert!(label.contains("hour"), "BL2897: long expiry must show hours, got '{}'", label);
    }

    #[test]
    fn bl2897_expiry_label_expired() {
        let alert = sample_alert("a1", AlertSeverity::Warning, 100);
        let label = alert.expiry_label(1000 + 200);
        assert_eq!(label, "Expired", "BL2897: expired alert must say 'Expired'");
    }

    #[test]
    fn bl2897_manager_update_filters_expired() {
        let mut mgr = AlertManager::new();
        let alerts = vec![
            sample_alert("active", AlertSeverity::Warning, 3600),
            sample_alert("expired", AlertSeverity::Warning, 100),
        ];
        mgr.update(alerts, 1000 + 200);
        assert_eq!(mgr.active_count(), 1, "BL2897: expired alerts must be filtered");
        assert_eq!(mgr.active[0].id, "active");
    }

    #[test]
    fn bl2897_manager_dismiss_removes_and_tracks() {
        let mut mgr = AlertManager::new();
        mgr.update(vec![sample_alert("a1", AlertSeverity::Warning, 3600)], 1000);
        assert_eq!(mgr.active_count(), 1);
        mgr.dismiss("a1");
        assert_eq!(mgr.active_count(), 0, "BL2897: dismissed alert must be removed");
        assert!(mgr.dismissed_ids.contains(&"a1".to_string()));
    }

    #[test]
    fn bl2897_dismissed_alert_does_not_reappear() {
        let mut mgr = AlertManager::new();
        mgr.update(vec![sample_alert("a1", AlertSeverity::Warning, 3600)], 1000);
        mgr.dismiss("a1");
        // Re-poll with same alert ID.
        mgr.update(vec![sample_alert("a1", AlertSeverity::Warning, 7200)], 1000);
        assert_eq!(
            mgr.active_count(), 0,
            "BL2897: dismissed alert must not reappear on re-poll"
        );
    }

    #[test]
    fn bl2897_clear_dismissed_allows_reappearance() {
        let mut mgr = AlertManager::new();
        mgr.update(vec![sample_alert("a1", AlertSeverity::Warning, 3600)], 1000);
        mgr.dismiss("a1");
        mgr.clear_dismissed();
        // Re-poll with same alert ID after clearing dismissed.
        mgr.update(vec![sample_alert("a1", AlertSeverity::Warning, 7200)], 1000);
        assert_eq!(
            mgr.active_count(), 1,
            "BL2897: alert must reappear after clearing dismissed list"
        );
    }

    #[test]
    fn bl2897_multiple_alerts_stacked() {
        let mut mgr = AlertManager::new();
        let alerts = vec![
            sample_alert("a1", AlertSeverity::Warning, 3600),
            sample_alert("a2", AlertSeverity::Watch, 3600),
            sample_alert("a3", AlertSeverity::Advisory, 3600),
        ];
        mgr.update(alerts, 1000);
        assert_eq!(mgr.active_count(), 3, "BL2897: multiple alerts must all be active");
    }

    #[test]
    fn bl2897_active_sorted_by_severity() {
        let mut mgr = AlertManager::new();
        let alerts = vec![
            sample_alert("advisory", AlertSeverity::Advisory, 3600),
            sample_alert("warning", AlertSeverity::Warning, 3600),
            sample_alert("watch", AlertSeverity::Watch, 3600),
        ];
        mgr.update(alerts, 1000);
        let sorted = mgr.active_sorted();
        assert_eq!(sorted[0].severity, AlertSeverity::Warning, "BL2897: Warning must sort first");
        assert_eq!(sorted[1].severity, AlertSeverity::Watch, "BL2897: Watch must sort second");
        assert_eq!(sorted[2].severity, AlertSeverity::Advisory, "BL2897: Advisory must sort last");
    }

    #[test]
    fn bl2897_has_active_reflects_state() {
        let mut mgr = AlertManager::new();
        assert!(!mgr.has_active(), "BL2897: empty manager must not have active alerts");
        mgr.update(vec![sample_alert("a1", AlertSeverity::Warning, 3600)], 1000);
        assert!(mgr.has_active());
        mgr.dismiss("a1");
        assert!(!mgr.has_active());
    }

    #[test]
    fn bl2897_alert_serialization_roundtrip() {
        let alert = sample_alert("test", AlertSeverity::Warning, 3600);
        let json = serde_json::to_string(&alert).expect("BL2897: serialization must succeed");
        let restored: WeatherAlert = serde_json::from_str(&json).expect("BL2897: deserialization must succeed");
        assert_eq!(alert, restored, "BL2897: roundtrip must preserve alert data");
    }

    #[test]
    fn bl2897_manager_serialization_roundtrip() {
        let mut mgr = AlertManager::new();
        mgr.update(vec![sample_alert("a1", AlertSeverity::Warning, 3600)], 1000);
        mgr.dismiss("a1");
        let json = serde_json::to_string(&mgr).expect("BL2897: manager serialization must succeed");
        let restored: AlertManager = serde_json::from_str(&json).expect("BL2897: manager deserialization must succeed");
        assert_eq!(restored.dismissed_ids, mgr.dismissed_ids);
        assert_eq!(restored.active.len(), mgr.active.len());
    }

    #[test]
    fn bl2897_open_meteo_alerts_url_format() {
        let url = open_meteo_alerts_url(51.5074, -0.1278);
        assert!(url.starts_with("https://api.open-meteo.com/v1/forecast"));
        assert!(url.contains("latitude=51.5074"));
        assert!(url.contains("longitude=-0.1278"));
        assert!(url.contains("alert_type=all"));
    }

    #[test]
    fn bl2897_dismiss_nonexistent_alert_is_safe() {
        let mut mgr = AlertManager::new();
        mgr.dismiss("nonexistent"); // Must not panic.
        assert_eq!(mgr.active_count(), 0);
        assert_eq!(mgr.dismissed_ids.len(), 1);
    }
}