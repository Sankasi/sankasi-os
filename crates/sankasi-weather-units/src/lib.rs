//! BL2895: Weather unit conversion and preference model.
//!
//! Provides temperature (°C ↔ °F) and wind speed (km/h ↔ mph) conversion,
//! unit enums with labels, and a serialisable preference struct for GSettings
//! persistence. Conversions are exact: wind uses factor 1.60934, temperature
//! uses the standard formula F = C × 9/5 + 32.
//!
//! BL2893: Weather location permission and source model — geoclue2 with
//! accuracy ≤ 1 km, manual city fallback, Auto/Manual badge, skeleton loading.

/// BL2893: Location permission, source, skeleton loading, and refresh trigger.
pub mod bl2893_location;
/// BL3159: Geoclue2 D-Bus wiring with 5 s timeout and cached last-known fallback.
pub mod bl3159_geoclue_wiring;

use serde::{Deserialize, Serialize};

/// Exact conversion factor: 1 mile = 1.60934 kilometres.
pub const KM_PER_MILE: f64 = 1.60934;

/// Temperature unit choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TempUnit {
    Celsius,
    Fahrenheit,
}

impl TempUnit {
    /// Label shown next to numeric values.
    pub fn label(self) -> &'static str {
        match self {
            TempUnit::Celsius => "°C",
            TempUnit::Fahrenheit => "°F",
        }
    }

    /// GSettings key name.
    pub fn as_str(self) -> &'static str {
        match self {
            TempUnit::Celsius => "celsius",
            TempUnit::Fahrenheit => "fahrenheit",
        }
    }

    /// Parse from GSettings string value.
    pub fn from_str(s: &str) -> Self {
        match s {
            "fahrenheit" => TempUnit::Fahrenheit,
            _ => TempUnit::Celsius,
        }
    }
}

impl Default for TempUnit {
    fn default() -> Self {
        TempUnit::Celsius
    }
}

/// Wind speed unit choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindUnit {
    KmH,
    Mph,
}

impl WindUnit {
    /// Label shown next to numeric values.
    pub fn label(self) -> &'static str {
        match self {
            WindUnit::KmH => "km/h",
            WindUnit::Mph => "mph",
        }
    }

    /// GSettings key name.
    pub fn as_str(self) -> &'static str {
        match self {
            WindUnit::KmH => "kmh",
            WindUnit::Mph => "mph",
        }
    }

    /// Parse from GSettings string value.
    pub fn from_str(s: &str) -> Self {
        match s {
            "mph" => WindUnit::Mph,
            _ => WindUnit::KmH,
        }
    }
}

impl Default for WindUnit {
    fn default() -> Self {
        WindUnit::KmH
    }
}

/// Persisted weather unit preferences (serialised to GSettings).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeatherPreferences {
    pub temp: TempUnit,
    pub wind: WindUnit,
}

impl Default for WeatherPreferences {
    fn default() -> Self {
        Self {
            temp: TempUnit::default(),
            wind: WindUnit::default(),
        }
    }
}

impl WeatherPreferences {
    /// Create preferences with explicit units.
    pub fn new(temp: TempUnit, wind: WindUnit) -> Self {
        Self { temp, wind }
    }

    /// Serialise to JSON for GSettings storage.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Deserialise from JSON stored in GSettings.
    pub fn from_json(json: &str) -> Self {
        serde_json::from_str(json).unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------
// Temperature conversion
// ---------------------------------------------------------------------------

/// Convert Celsius to Fahrenheit: F = C × 9/5 + 32.
pub fn celsius_to_fahrenheit(c: f64) -> f64 {
    c * 9.0 / 5.0 + 32.0
}

/// Convert Fahrenheit to Celsius: C = (F − 32) × 5/9.
pub fn fahrenheit_to_celsius(f: f64) -> f64 {
    (f - 32.0) * 5.0 / 9.0
}

/// Display a temperature value in the chosen unit.
/// Input is always in Celsius (the canonical storage unit).
/// Returns the converted value rounded to one decimal place.
pub fn display_temp(celsius: f64, unit: TempUnit) -> f64 {
    let raw = match unit {
        TempUnit::Celsius => celsius,
        TempUnit::Fahrenheit => celsius_to_fahrenheit(celsius),
    };
    (raw * 10.0).round() / 10.0
}

/// Format a temperature for display: value + unit label.
pub fn format_temp(celsius: f64, unit: TempUnit) -> String {
    let v = display_temp(celsius, unit);
    // Show integer when there is no fractional part.
    if v == v.trunc() {
        format!("{}{}", v as i64, unit.label())
    } else {
        format!("{v:.1}{}", unit.label())
    }
}

// ---------------------------------------------------------------------------
// Wind speed conversion
// ---------------------------------------------------------------------------

/// Convert km/h to mph using exact factor 1.60934.
pub fn kmh_to_mph(kmh: f64) -> f64 {
    kmh / KM_PER_MILE
}

/// Convert mph to km/h using exact factor 1.60934.
pub fn mph_to_kmh(mph: f64) -> f64 {
    mph * KM_PER_MILE
}

/// Display a wind speed value in the chosen unit.
/// Input is always in km/h (the canonical storage unit).
/// Returns the converted value rounded to one decimal place.
pub fn display_wind(kmh: f64, unit: WindUnit) -> f64 {
    let raw = match unit {
        WindUnit::KmH => kmh,
        WindUnit::Mph => kmh_to_mph(kmh),
    };
    (raw * 10.0).round() / 10.0
}

/// Format a wind speed for display: value + unit label.
pub fn format_wind(kmh: f64, unit: WindUnit) -> String {
    let v = display_wind(kmh, unit);
    if v == v.trunc() {
        format!("{} {}", v as i64, unit.label())
    } else {
        format!("{v:.1} {}", unit.label())
    }
}

#[cfg(test)]
mod bl2895_tests {
    use super::*;

    // ── Temperature conversion ────────────────────────────────────────────

    #[test]
    fn bl2895_zero_celsius_is_32_fahrenheit() {
        let f = celsius_to_fahrenheit(0.0);
        assert!((f - 32.0).abs() < 0.001, "0°C must be 32°F, got {f}");
    }

    #[test]
    fn bl2895_100_celsius_is_212_fahrenheit() {
        let f = celsius_to_fahrenheit(100.0);
        assert!((f - 212.0).abs() < 0.001, "100°C must be 212°F, got {f}");
    }

    #[test]
    fn bl2895_negative_40_is_same_in_both() {
        let f = celsius_to_fahrenheit(-40.0);
        assert!((f - (-40.0)).abs() < 0.001, "-40°C must be -40°F, got {f}");
    }

    #[test]
    fn bl2895_fahrenheit_to_celsius_roundtrip() {
        for c in [-20.0, 0.0, 15.5, 37.0, 100.0] {
            let f = celsius_to_fahrenheit(c);
            let back = fahrenheit_to_celsius(f);
            assert!(
                (back - c).abs() < 0.001,
                "roundtrip failed for {c}°C → {f}°F → {back}°C"
            );
        }
    }

    #[test]
    fn bl2895_display_temp_celsius_passthrough() {
        assert_eq!(display_temp(22.5, TempUnit::Celsius), 22.5);
        assert_eq!(display_temp(0.0, TempUnit::Celsius), 0.0);
    }

    #[test]
    fn bl2895_display_temp_fahrenheit_converts() {
        // 0°C → 32°F
        assert_eq!(display_temp(0.0, TempUnit::Fahrenheit), 32.0);
        // 20°C → 68°F
        assert_eq!(display_temp(20.0, TempUnit::Fahrenheit), 68.0);
    }

    #[test]
    fn bl2895_format_temp_shows_unit_label() {
        assert_eq!(format_temp(0.0, TempUnit::Celsius), "0°C");
        assert_eq!(format_temp(0.0, TempUnit::Fahrenheit), "32°F");
        assert_eq!(format_temp(22.5, TempUnit::Celsius), "22.5°C");
    }

    // ── Wind speed conversion ─────────────────────────────────────────────

    #[test]
    fn bl2895_100_kmh_is_62_1_mph() {
        let mph = kmh_to_mph(100.0);
        let rounded = (mph * 10.0).round() / 10.0;
        assert!(
            (rounded - 62.1).abs() < 0.05,
            "100 km/h must display as 62.1 mph, got {rounded}"
        );
    }

    #[test]
    fn bl2895_wind_conversion_uses_exact_factor() {
        // Verify the exact factor 1.60934 is used.
        let mph = 100.0 / KM_PER_MILE;
        assert_eq!(mph, kmh_to_mph(100.0));
    }

    #[test]
    fn bl2895_mph_to_kmh_roundtrip() {
        for kmh in [0.0, 50.0, 100.0, 120.5, 200.0] {
            let mph = kmh_to_mph(kmh);
            let back = mph_to_kmh(mph);
            assert!(
                (back - kmh).abs() < 0.001,
                "roundtrip failed for {kmh} km/h → {mph} mph → {back} km/h"
            );
        }
    }

    #[test]
    fn bl2895_display_wind_kmh_passthrough() {
        assert_eq!(display_wind(45.0, WindUnit::KmH), 45.0);
    }

    #[test]
    fn bl2895_display_wind_mph_converts() {
        let mph = display_wind(100.0, WindUnit::Mph);
        assert!(
            (mph - 62.1).abs() < 0.05,
            "100 km/h must display as ~62.1 mph, got {mph}"
        );
    }

    #[test]
    fn bl2895_format_wind_shows_unit_label() {
        assert_eq!(format_wind(45.0, WindUnit::KmH), "45 km/h");
        let mph_str = format_wind(100.0, WindUnit::Mph);
        assert!(mph_str.contains("mph"), "must contain mph label: {mph_str}");
        assert!(
            mph_str.contains("62.1"),
            "must show 62.1: {mph_str}"
        );
    }

    // ── Unit labels ───────────────────────────────────────────────────────

    #[test]
    fn bl2895_temp_unit_labels() {
        assert_eq!(TempUnit::Celsius.label(), "°C");
        assert_eq!(TempUnit::Fahrenheit.label(), "°F");
    }

    #[test]
    fn bl2895_wind_unit_labels() {
        assert_eq!(WindUnit::KmH.label(), "km/h");
        assert_eq!(WindUnit::Mph.label(), "mph");
    }

    // ── Preference persistence ────────────────────────────────────────────

    #[test]
    fn bl2895_preferences_default_is_metric() {
        let p = WeatherPreferences::default();
        assert_eq!(p.temp, TempUnit::Celsius);
        assert_eq!(p.wind, WindUnit::KmH);
    }

    #[test]
    fn bl2895_preferences_json_roundtrip() {
        let p = WeatherPreferences::new(TempUnit::Fahrenheit, WindUnit::Mph);
        let json = p.to_json();
        let back = WeatherPreferences::from_json(&json);
        assert_eq!(back.temp, TempUnit::Fahrenheit);
        assert_eq!(back.wind, WindUnit::Mph);
    }

    #[test]
    fn bl2895_preferences_from_invalid_json_returns_default() {
        let p = WeatherPreferences::from_json("not valid json");
        assert_eq!(p, WeatherPreferences::default());
    }

    #[test]
    fn bl2895_preferences_retained_after_serialisation() {
        // Simulates "restart app, assert preference retained".
        let original = WeatherPreferences::new(TempUnit::Fahrenheit, WindUnit::Mph);
        let stored = original.to_json();
        // Simulate app restart: deserialise from stored value.
        let restored = WeatherPreferences::from_json(&stored);
        assert_eq!(restored.temp, original.temp, "temp preference must survive restart");
        assert_eq!(restored.wind, original.wind, "wind preference must survive restart");
    }

    #[test]
    fn bl2895_temp_unit_gsettings_strings() {
        assert_eq!(TempUnit::Celsius.as_str(), "celsius");
        assert_eq!(TempUnit::Fahrenheit.as_str(), "fahrenheit");
        assert_eq!(TempUnit::from_str("fahrenheit"), TempUnit::Fahrenheit);
        assert_eq!(TempUnit::from_str("celsius"), TempUnit::Celsius);
        assert_eq!(TempUnit::from_str("unknown"), TempUnit::Celsius);
    }

    #[test]
    fn bl2895_wind_unit_gsettings_strings() {
        assert_eq!(WindUnit::KmH.as_str(), "kmh");
        assert_eq!(WindUnit::Mph.as_str(), "mph");
        assert_eq!(WindUnit::from_str("mph"), WindUnit::Mph);
        assert_eq!(WindUnit::from_str("kmh"), WindUnit::KmH);
        assert_eq!(WindUnit::from_str("unknown"), WindUnit::KmH);
    }

    #[test]
    fn bl2895_km_per_mile_constant() {
        assert!((KM_PER_MILE - 1.60934).abs() < 1e-10);
    }
}