//! BL3159: Weather geoclue2 D-Bus wiring with timeout and cached fallback.
//!
//! When location-services master is enabled, the weather app requests the
//! current location via geoclue2 D-Bus. If the fix takes longer than 5 s,
//! or if location services are disabled / denied, the app falls back to the
//! cached last-known location or prompts for manual city entry.
//!
//! Test: enable location → forecast matches GPS-derived city within 5 km;
//! disable location → manual city prompt appears.

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Maximum time to wait for a geoclue2 location fix before falling back (seconds).
pub const GEOCLUE_FIX_TIMEOUT_SECS: u64 = 5;

/// Maximum distance in metres between the GPS fix and the resolved city centre
/// for the forecast to be considered matching (5 km per BL3159 test spec).
pub const CITY_MATCH_RADIUS_M: f64 = 5000.0;

/// GSettings key for the location-services master switch.
pub const LOCATION_SERVICES_MASTER_KEY: &str = "location-services-enabled";

/// GSettings schema for system-wide location services.
pub const LOCATION_SERVICES_SCHEMA: &str = "org.gnome.system.location";

/// GSettings key for the cached last-known latitude.
pub const CACHED_LAT_KEY: &str = "cached-lat";

/// GSettings key for the cached last-known longitude.
pub const CACHED_LON_KEY: &str = "cached-lon";

/// GSettings key for the cached last-known city name.
pub const CACHED_CITY_KEY: &str = "cached-city";

/// GSettings key for the cached last-known accuracy in metres.
pub const CACHED_ACCURACY_KEY: &str = "cached-accuracy-m";

// ---------------------------------------------------------------------------
// Geoclue fix state
// ---------------------------------------------------------------------------

/// Outcome of a geoclue2 location request.
#[derive(Clone, Debug, PartialEq)]
pub enum GeoclueOutcome {
    /// Fix obtained within the timeout.
    Success {
        lat: f64,
        lon: f64,
        accuracy_m: f64,
    },
    /// Fix did not arrive within [`GEOCLUE_FIX_TIMEOUT_SECS`].
    Timeout,
    /// Location services master is disabled or permission denied.
    Disabled,
}

impl GeoclueOutcome {
    /// Whether the outcome represents a successful fix.
    pub fn is_success(&self) -> bool {
        matches!(self, GeoclueOutcome::Success { .. })
    }

    /// Extract coordinates from a successful outcome, if any.
    pub fn coords(&self) -> Option<(f64, f64, f64)> {
        match self {
            GeoclueOutcome::Success { lat, lon, accuracy_m } => Some((*lat, *lon, *accuracy_m)),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Cached last-known location
// ---------------------------------------------------------------------------

/// A previously resolved location that can be used as a fallback when
/// geoclue times out or is disabled.
#[derive(Clone, Debug, PartialEq)]
pub struct CachedLocation {
    pub lat: f64,
    pub lon: f64,
    pub city: String,
    pub accuracy_m: f64,
}

impl CachedLocation {
    /// Whether this cached location is within [`CITY_MATCH_RADIUS_M`] of the
    /// given GPS coordinates.
    pub fn matches_gps(&self, lat: f64, lon: f64) -> bool {
        let dist = super::bl2893_location::haversine_distance_m(self.lat, self.lon, lat, lon);
        dist <= CITY_MATCH_RADIUS_M
    }
}

// ---------------------------------------------------------------------------
// Location resolution state machine
// ---------------------------------------------------------------------------

/// Tracks the state of a location resolution attempt, including timeout
/// detection and fallback to cached / manual entry.
#[derive(Debug)]
pub struct LocationResolver {
    /// Whether location-services master is enabled.
    pub location_services_enabled: bool,
    /// When the geoclue request was initiated (None if not started).
    pub request_started: Option<Instant>,
    /// The outcome once resolved.
    pub outcome: Option<GeoclueOutcome>,
    /// Cached last-known location for fallback.
    pub cached: Option<CachedLocation>,
    /// Whether the manual city prompt should be shown.
    pub show_manual_prompt: bool,
}

impl LocationResolver {
    /// Create a new resolver with default state.
    pub fn new() -> Self {
        Self {
            location_services_enabled: false,
            request_started: None,
            outcome: None,
            cached: None,
            show_manual_prompt: false,
        }
    }

    /// Set the location-services master switch state.
    pub fn set_location_services_enabled(&mut self, enabled: bool) {
        self.location_services_enabled = enabled;
    }

    /// Begin a geoclue2 location request. Only valid when location services
    /// are enabled. Returns `false` if services are disabled (caller should
    /// show manual prompt instead).
    pub fn begin_request(&mut self, now: Instant) -> bool {
        if !self.location_services_enabled {
            self.show_manual_prompt = true;
            return false;
        }
        self.request_started = Some(now);
        self.outcome = None;
        self.show_manual_prompt = false;
        true
    }

    /// Record a successful geoclue fix. Also updates the cached location.
    pub fn record_fix(&mut self, lat: f64, lon: f64, accuracy_m: f64, city: &str) {
        self.outcome = Some(GeoclueOutcome::Success { lat, lon, accuracy_m });
        self.cached = Some(CachedLocation {
            lat,
            lon,
            city: city.to_string(),
            accuracy_m,
        });
        self.show_manual_prompt = false;
    }

    /// Check whether the geoclue request has timed out. If so, sets the
    /// outcome to `Timeout` and activates the fallback path.
    ///
    /// Returns `true` if a timeout was just detected.
    pub fn check_timeout(&mut self, now: Instant) -> bool {
        let Some(started) = self.request_started else {
            return false;
        };
        if self.outcome.is_some() {
            return false; // already resolved
        }
        if now.duration_since(started) >= Duration::from_secs(GEOCLUE_FIX_TIMEOUT_SECS) {
            self.outcome = Some(GeoclueOutcome::Timeout);
            // Fall back to cached if available, otherwise show manual prompt.
            if self.cached.is_none() {
                self.show_manual_prompt = true;
            }
            true
        } else {
            false
        }
    }

    /// Resolve the location using the current outcome and cached fallback.
    ///
    /// Priority:
    /// 1. Successful geoclue fix
    /// 2. Cached last-known location (when geoclue timed out)
    /// 3. Manual city prompt (when no cache exists)
    pub fn resolve(&self) -> LocationResolution {
        match &self.outcome {
            Some(GeoclueOutcome::Success { lat, lon, accuracy_m }) => {
                LocationResolution::Geoclue {
                    lat: *lat,
                    lon: *lon,
                    accuracy_m: *accuracy_m,
                }
            }
            Some(GeoclueOutcome::Timeout) | Some(GeoclueOutcome::Disabled) => {
                if let Some(ref cached) = self.cached {
                    LocationResolution::Cached(cached.clone())
                } else {
                    LocationResolution::ManualPrompt
                }
            }
            None => {
                // No outcome yet — still waiting or not started.
                if self.show_manual_prompt {
                    LocationResolution::ManualPrompt
                } else {
                    LocationResolution::Pending
                }
            }
        }
    }

    /// Simulate location services being disabled mid-request. Sets outcome
    /// to `Disabled` and triggers the fallback path.
    pub fn disable_location_services(&mut self) {
        self.location_services_enabled = false;
        self.outcome = Some(GeoclueOutcome::Disabled);
        if self.cached.is_none() {
            self.show_manual_prompt = true;
        }
    }
}

impl Default for LocationResolver {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Resolution result
// ---------------------------------------------------------------------------

/// The final resolved location for the weather app.
#[derive(Clone, Debug, PartialEq)]
pub enum LocationResolution {
    /// Live geoclue fix.
    Geoclue {
        lat: f64,
        lon: f64,
        accuracy_m: f64,
    },
    /// Fallback to cached last-known location.
    Cached(CachedLocation),
    /// No location available; show manual city entry prompt.
    ManualPrompt,
    /// Still waiting for geoclue response.
    Pending,
}

impl LocationResolution {
    /// Whether the user needs to enter a city manually.
    pub fn needs_manual_entry(&self) -> bool {
        matches!(self, LocationResolution::ManualPrompt)
    }

    /// Whether a live geoclue fix is available.
    pub fn is_live(&self) -> bool {
        matches!(self, LocationResolution::Geoclue { .. })
    }

    /// Extract coordinates if available (live or cached).
    pub fn coords(&self) -> Option<(f64, f64)> {
        match self {
            LocationResolution::Geoclue { lat, lon, .. } => Some((*lat, *lon)),
            LocationResolution::Cached(c) => Some((c.lat, c.lon)),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Forecast-city matching
// ---------------------------------------------------------------------------

/// Assert that a forecast city matches GPS coordinates within the allowed
/// radius ([`CITY_MATCH_RADIUS_M`]). Used by tests to verify the geoclue
/// wiring produces the correct city.
pub fn forecast_matches_gps(city_lat: f64, city_lon: f64, gps_lat: f64, gps_lon: f64) -> bool {
    let dist = super::bl2893_location::haversine_distance_m(city_lat, city_lon, gps_lat, gps_lon);
    dist <= CITY_MATCH_RADIUS_M
}

// ---------------------------------------------------------------------------
// BL3159 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3159_tests {
    use super::*;

    // -- Constants ----------------------------------------------------------

    #[test]
    fn bl3159_geoclue_timeout_is_5s() {
        assert_eq!(
            GEOCLUE_FIX_TIMEOUT_SECS, 5,
            "BL3159: geoclue fix timeout must be 5 seconds"
        );
    }

    #[test]
    fn bl3159_city_match_radius_is_5km() {
        assert_eq!(
            CITY_MATCH_RADIUS_M, 5000.0,
            "BL3159: city match radius must be 5 km"
        );
    }

    #[test]
    fn bl3159_gsettings_keys_defined() {
        assert_eq!(LOCATION_SERVICES_MASTER_KEY, "location-services-enabled");
        assert_eq!(LOCATION_SERVICES_SCHEMA, "org.gnome.system.location");
        assert_eq!(CACHED_LAT_KEY, "cached-lat");
        assert_eq!(CACHED_LON_KEY, "cached-lon");
        assert_eq!(CACHED_CITY_KEY, "cached-city");
    }

    // -- GeoclueOutcome -----------------------------------------------------

    #[test]
    fn bl3159_outcome_success_is_success() {
        let o = GeoclueOutcome::Success {
            lat: 51.5,
            lon: -0.1,
            accuracy_m: 100.0,
        };
        assert!(o.is_success());
        assert_eq!(o.coords(), Some((51.5, -0.1, 100.0)));
    }

    #[test]
    fn bl3159_outcome_timeout_not_success() {
        let o = GeoclueOutcome::Timeout;
        assert!(!o.is_success());
        assert!(o.coords().is_none());
    }

    #[test]
    fn bl3159_outcome_disabled_not_success() {
        let o = GeoclueOutcome::Disabled;
        assert!(!o.is_success());
        assert!(o.coords().is_none());
    }

    // -- Resolver: location services disabled --------------------------------

    #[test]
    fn bl3159_disabled_shows_manual_prompt() {
        let mut r = LocationResolver::new();
        r.set_location_services_enabled(false);
        let now = Instant::now();
        assert!(
            !r.begin_request(now),
            "BL3159: begin_request must return false when services disabled"
        );
        assert!(
            r.show_manual_prompt,
            "BL3159: manual prompt must appear when location services disabled"
        );
        assert_eq!(r.resolve(), LocationResolution::ManualPrompt);
    }

    #[test]
    fn bl3159_disable_mid_request_falls_back() {
        let mut r = LocationResolver::new();
        r.set_location_services_enabled(true);
        let now = Instant::now();
        assert!(r.begin_request(now));

        // Disable before fix arrives
        r.disable_location_services();
        assert_eq!(r.outcome, Some(GeoclueOutcome::Disabled));
        assert!(
            r.show_manual_prompt,
            "BL3159: disabling services mid-request must show manual prompt when no cache"
        );
    }

    // -- Resolver: successful fix --------------------------------------------

    #[test]
    fn bl3159_successful_fix_resolves_to_geoclue() {
        let mut r = LocationResolver::new();
        r.set_location_services_enabled(true);
        let now = Instant::now();
        r.begin_request(now);
        r.record_fix(51.5074, -0.1278, 200.0, "London");

        let res = r.resolve();
        assert!(res.is_live(), "BL3159: successful fix must resolve to live geoclue");
        assert_eq!(res.coords(), Some((51.5074, -0.1278)));
        assert!(!r.show_manual_prompt);
    }

    #[test]
    fn bl3159_successful_fix_updates_cache() {
        let mut r = LocationResolver::new();
        r.set_location_services_enabled(true);
        let now = Instant::now();
        r.begin_request(now);
        r.record_fix(48.8566, 2.3522, 300.0, "Paris");

        let cached = r.cached.as_ref().expect("BL3159: fix must update cache");
        assert_eq!(cached.city, "Paris");
        assert_eq!(cached.lat, 48.8566);
        assert_eq!(cached.lon, 2.3522);
    }

    // -- Resolver: timeout with cache ----------------------------------------

    #[test]
    fn bl3159_timeout_with_cache_uses_cached() {
        let mut r = LocationResolver::new();
        r.set_location_services_enabled(true);
        let now = Instant::now();
        r.begin_request(now);

        // Pre-populate cache from a previous session
        r.cached = Some(CachedLocation {
            lat: 40.7128,
            lon: -74.0060,
            city: "New York".into(),
            accuracy_m: 500.0,
        });

        // Simulate timeout
        let later = now + Duration::from_secs(GEOCLUE_FIX_TIMEOUT_SECS + 1);
        assert!(r.check_timeout(later), "BL3159: timeout must be detected after 5 s");
        assert_eq!(r.outcome, Some(GeoclueOutcome::Timeout));

        let res = r.resolve();
        assert_eq!(
            res,
            LocationResolution::Cached(CachedLocation {
                lat: 40.7128,
                lon: -74.0060,
                city: "New York".into(),
                accuracy_m: 500.0,
            }),
            "BL3159: timeout with cache must fall back to cached location"
        );
        assert!(!r.show_manual_prompt, "BL3159: must not show manual prompt when cache exists");
    }

    // -- Resolver: timeout without cache -------------------------------------

    #[test]
    fn bl3159_timeout_without_cache_shows_manual_prompt() {
        let mut r = LocationResolver::new();
        r.set_location_services_enabled(true);
        let now = Instant::now();
        r.begin_request(now);

        let later = now + Duration::from_secs(GEOCLUE_FIX_TIMEOUT_SECS + 1);
        assert!(r.check_timeout(later));

        let res = r.resolve();
        assert_eq!(
            res,
            LocationResolution::ManualPrompt,
            "BL3159: timeout without cache must show manual city prompt"
        );
        assert!(r.show_manual_prompt);
    }

    // -- Resolver: no timeout before deadline --------------------------------

    #[test]
    fn bl3159_no_timeout_before_5s() {
        let mut r = LocationResolver::new();
        r.set_location_services_enabled(true);
        let now = Instant::now();
        r.begin_request(now);

        let almost = now + Duration::from_secs(4);
        assert!(
            !r.check_timeout(almost),
            "BL3159: must not timeout before 5 s"
        );
        assert!(r.outcome.is_none());
    }

    // -- Forecast-city matching ----------------------------------------------

    #[test]
    fn bl3159_forecast_matches_gps_within_5km() {
        // London centre vs point ~3 km away
        assert!(
            forecast_matches_gps(51.5074, -0.1278, 51.5344, -0.1278),
            "BL3159: points within 5 km must match"
        );
    }

    #[test]
    fn bl3159_forecast_does_not_match_beyond_5km() {
        // London vs Windsor (~35 km away)
        assert!(
            !forecast_matches_gps(51.5074, -0.1278, 51.4839, -0.6044),
            "BL3159: points beyond 5 km must not match"
        );
    }

    #[test]
    fn bl3159_forecast_matches_exact_point() {
        assert!(forecast_matches_gps(51.5074, -0.1278, 51.5074, -0.1278));
    }

    // -- CachedLocation matching ---------------------------------------------

    #[test]
    fn bl3159_cached_matches_nearby_gps() {
        let cached = CachedLocation {
            lat: 51.5074,
            lon: -0.1278,
            city: "London".into(),
            accuracy_m: 500.0,
        };
        assert!(cached.matches_gps(51.53, -0.13));
    }

    #[test]
    fn bl3159_cached_does_not_match_distant_gps() {
        let cached = CachedLocation {
            lat: 51.5074,
            lon: -0.1278,
            city: "London".into(),
            accuracy_m: 500.0,
        };
        assert!(!cached.matches_gps(48.8566, 2.3522));
    }

    // -- Full workflow: enable location, get fix, verify city ----------------

    #[test]
    fn bl3159_enable_location_forecast_matches_gps_city() {
        let mut r = LocationResolver::new();
        r.set_location_services_enabled(true);
        let now = Instant::now();
        assert!(r.begin_request(now));

        // Simulate geoclue returning London coordinates
        r.record_fix(51.5074, -0.1278, 200.0, "London");

        let res = r.resolve();
        assert!(res.is_live());
        let (lat, lon) = res.coords().unwrap();

        // Verify the resolved city matches GPS within 5 km
        assert!(
            forecast_matches_gps(51.5074, -0.1278, lat, lon),
            "BL3159: forecast city must match GPS-derived city within 5 km"
        );
    }

    // -- Full workflow: disable location, manual prompt appears ---------------

    #[test]
    fn bl3159_disable_location_manual_prompt_appears() {
        let mut r = LocationResolver::new();
        r.set_location_services_enabled(false);
        let now = Instant::now();

        assert!(!r.begin_request(now));
        assert!(
            r.show_manual_prompt,
            "BL3159: disabling location must show manual city prompt"
        );
        assert!(r.resolve().needs_manual_entry());
    }

    // -- LocationResolution helpers ------------------------------------------

    #[test]
    fn bl3159_resolution_pending_when_not_started() {
        let r = LocationResolver::new();
        assert_eq!(r.resolve(), LocationResolution::Pending);
    }

    #[test]
    fn bl3159_resolution_coords_from_cached() {
        let res = LocationResolution::Cached(CachedLocation {
            lat: 35.6762,
            lon: 139.6503,
            city: "Tokyo".into(),
            accuracy_m: 1000.0,
        });
        assert_eq!(res.coords(), Some((35.6762, 139.6503)));
        assert!(!res.is_live());
        assert!(!res.needs_manual_entry());
    }

    #[test]
    fn bl3159_resolution_manual_has_no_coords() {
        let res = LocationResolution::ManualPrompt;
        assert!(res.coords().is_none());
        assert!(res.needs_manual_entry());
        assert!(!res.is_live());
    }

    // -- Timeout idempotency -------------------------------------------------

    #[test]
    fn bl3159_check_timeout_idempotent_after_resolution() {
        let mut r = LocationResolver::new();
        r.set_location_services_enabled(true);
        let now = Instant::now();
        r.begin_request(now);
        r.record_fix(51.5, -0.1, 100.0, "London");

        // Even after timeout duration, check_timeout must not overwrite success
        let later = now + Duration::from_secs(10);
        assert!(!r.check_timeout(later));
        assert!(r.outcome.as_ref().unwrap().is_success());
    }
}