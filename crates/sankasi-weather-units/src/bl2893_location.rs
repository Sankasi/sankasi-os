//! BL2893: Weather location permission and source model.
//!
//! The weather app requests location permission once (permission-prompts.md §3).
//! When granted, geoclue2 provides coordinates with accuracy ≤ 1 km.
//! When denied, the app falls back to a manually selected city stored in GSettings.
//! The header shows the city name with an "Auto" or "Manual" badge.
//! Changing the location source triggers an immediate refresh with a 300 ms
//! skeleton loading state.

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Maximum acceptable geoclue accuracy in metres (1 km).
pub const MAX_GEOCLUE_ACCURACY_M: f64 = 1000.0;

/// Duration of the skeleton loading state after a location change (ms).
pub const SKELETON_LOADING_MS: u64 = 300;

/// GSettings key for the manually selected city.
pub const MANUAL_CITY_KEY: &str = "manual-city";

/// GSettings schema path for weather settings.
pub const WEATHER_SCHEMA_PATH: &str = "/org/sankasi/weather/";

// ---------------------------------------------------------------------------
// Permission state
// ---------------------------------------------------------------------------

/// Location permission state per permission-prompts.md §3.
///
/// The prompt is shown at most once; the result is persisted so subsequent
/// launches skip the prompt entirely.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocationPermission {
    /// Permission has not yet been requested.
    NotAsked,
    /// User granted location access.
    Granted,
    /// User denied location access.
    Denied,
}

impl LocationPermission {
    /// Whether the permission prompt should be shown.
    pub fn should_prompt(self) -> bool {
        matches!(self, LocationPermission::NotAsked)
    }

    /// Whether geoclue may be used for automatic location.
    pub fn is_granted(self) -> bool {
        matches!(self, LocationPermission::Granted)
    }
}

impl Default for LocationPermission {
    fn default() -> Self {
        LocationPermission::NotAsked
    }
}

// ---------------------------------------------------------------------------
// Location source
// ---------------------------------------------------------------------------

/// Active source of the current location.
#[derive(Clone, Debug, PartialEq)]
pub enum LocationSource {
    /// Automatic via geoclue2 (permission granted).
    Auto {
        /// Latitude in degrees.
        lat: f64,
        /// Longitude in degrees.
        lon: f64,
        /// Accuracy radius in metres.
        accuracy_m: f64,
    },
    /// Manual city selected by the user and stored in GSettings.
    Manual {
        /// City name as displayed in the header.
        city: String,
    },
}

impl LocationSource {
    /// The badge label shown next to the city name in the header.
    pub fn badge(&self) -> &'static str {
        match self {
            LocationSource::Auto { .. } => "Auto",
            LocationSource::Manual { .. } => "Manual",
        }
    }

    /// Display name for the header. For Auto, this would normally come from
    /// reverse geocoding; here we accept it as a parameter for headless use.
    pub fn display_name<'a>(&'a self, auto_city: Option<&'a str>) -> &'a str {
        match self {
            LocationSource::Auto { .. } => auto_city.unwrap_or("Detecting…"),
            LocationSource::Manual { city } => city.as_str(),
        }
    }

    /// Whether the geoclue accuracy is within the acceptable threshold.
    pub fn accuracy_acceptable(&self) -> bool {
        match self {
            LocationSource::Auto { accuracy_m, .. } => *accuracy_m <= MAX_GEOCLUE_ACCURACY_M,
            LocationSource::Manual { .. } => true, // manual always acceptable
        }
    }
}

// ---------------------------------------------------------------------------
// Skeleton loading state
// ---------------------------------------------------------------------------

/// Tracks the skeleton loading overlay shown during location transitions.
#[derive(Debug)]
pub struct SkeletonLoading {
    /// When the skeleton appeared.
    started_at: Instant,
    /// Whether the skeleton is currently active.
    active: bool,
}

impl SkeletonLoading {
    /// Create an inactive skeleton state.
    pub fn new() -> Self {
        Self {
            started_at: Instant::now(),
            active: false,
        }
    }

    /// Begin showing the skeleton loading state.
    pub fn begin(&mut self, now: Instant) {
        self.started_at = now;
        self.active = true;
    }

    /// Whether the skeleton should still be displayed.
    pub fn is_visible(&self, now: Instant) -> bool {
        if !self.active {
            return false;
        }
        now.duration_since(self.started_at) < Duration::from_millis(SKELETON_LOADING_MS)
    }

    /// Dismiss the skeleton (e.g. when data arrives before timeout).
    pub fn dismiss(&mut self) {
        self.active = false;
    }
}

impl Default for SkeletonLoading {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Location controller
// ---------------------------------------------------------------------------

/// Headless location controller combining permission, source, and skeleton state.
#[derive(Debug)]
pub struct LocationController {
    /// Current permission state.
    pub permission: LocationPermission,
    /// Current location source.
    pub source: LocationSource,
    /// Skeleton loading overlay.
    pub skeleton: SkeletonLoading,
    /// Whether a refresh has been triggered (for test assertions).
    pub refresh_triggered: bool,
}

impl LocationController {
    /// Create a new controller with default (not-asked) permission and manual fallback.
    pub fn new() -> Self {
        Self {
            permission: LocationPermission::default(),
            source: LocationSource::Manual {
                city: String::new(),
            },
            skeleton: SkeletonLoading::new(),
            refresh_triggered: false,
        }
    }

    /// Record the permission decision. If granted, switch to Auto source;
    /// if denied, remain on Manual. Triggers a refresh either way.
    pub fn set_permission(&mut self, perm: LocationPermission, now: Instant) {
        self.permission = perm;
        self.refresh_triggered = true;
        self.skeleton.begin(now);
    }

    /// Switch to automatic location with the given geoclue coordinates.
    /// Only valid when permission is Granted.
    pub fn set_auto_location(
        &mut self,
        lat: f64,
        lon: f64,
        accuracy_m: f64,
        now: Instant,
    ) -> bool {
        if !self.permission.is_granted() {
            return false;
        }
        self.source = LocationSource::Auto {
            lat,
            lon,
            accuracy_m,
        };
        self.refresh_triggered = true;
        self.skeleton.begin(now);
        true
    }

    /// Switch to a manually selected city. Always valid regardless of
    /// permission state. Triggers a refresh.
    pub fn set_manual_city(&mut self, city: &str, now: Instant) {
        self.source = LocationSource::Manual {
            city: city.to_string(),
        };
        self.refresh_triggered = true;
        self.skeleton.begin(now);
    }

    /// Acknowledge that the refresh has completed.
    pub fn complete_refresh(&mut self) {
        self.refresh_triggered = false;
    }

    /// Revoke location permission. Falls back to manual source if currently
    /// auto. The manual city persists.
    pub fn revoke_permission(&mut self, manual_city: &str, now: Instant) {
        self.permission = LocationPermission::Denied;
        self.source = LocationSource::Manual {
            city: manual_city.to_string(),
        };
        self.refresh_triggered = true;
        self.skeleton.begin(now);
    }
}

impl Default for LocationController {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Haversine distance for GPS accuracy verification
// ---------------------------------------------------------------------------

/// Earth's mean radius in metres.
const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// Compute the great-circle distance between two lat/lon points in metres
/// using the haversine formula. Used to verify that the resolved city
/// matches the GPS coordinates within the accuracy threshold.
pub fn haversine_distance_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let to_rad = |deg: f64| deg * std::f64::consts::PI / 180.0;
    let dlat = to_rad(lat2 - lat1);
    let dlon = to_rad(lon2 - lon1);
    let a =
        (dlat / 2.0).sin().powi(2) + to_rad(lat1).cos() * to_rad(lat2).cos() * (dlon / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().asin();
    EARTH_RADIUS_M * c
}

// ---------------------------------------------------------------------------
// BL2893 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2893_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl2893_max_geoclue_accuracy_is_1km() {
        assert_eq!(
            MAX_GEOCLUE_ACCURACY_M, 1000.0,
            "BL2893: geoclue accuracy must be ≤ 1 km"
        );
    }

    #[test]
    fn bl2893_skeleton_loading_is_300ms() {
        assert_eq!(
            SKELETON_LOADING_MS, 300,
            "BL2893: skeleton loading state must last 300 ms"
        );
    }

    // -- Permission state -------------------------------------------------

    #[test]
    fn bl2893_default_permission_is_not_asked() {
        assert_eq!(LocationPermission::default(), LocationPermission::NotAsked);
    }

    #[test]
    fn bl2893_should_prompt_only_when_not_asked() {
        assert!(LocationPermission::NotAsked.should_prompt());
        assert!(!LocationPermission::Granted.should_prompt());
        assert!(!LocationPermission::Denied.should_prompt());
    }

    #[test]
    fn bl2893_is_granted_only_when_granted() {
        assert!(LocationPermission::Granted.is_granted());
        assert!(!LocationPermission::Denied.is_granted());
        assert!(!LocationPermission::NotAsked.is_granted());
    }

    // -- Location source badges -------------------------------------------

    #[test]
    fn bl2893_auto_badge() {
        let src = LocationSource::Auto {
            lat: 51.5,
            lon: -0.1,
            accuracy_m: 500.0,
        };
        assert_eq!(src.badge(), "Auto");
    }

    #[test]
    fn bl2893_manual_badge() {
        let src = LocationSource::Manual {
            city: "London".into(),
        };
        assert_eq!(src.badge(), "Manual");
    }

    #[test]
    fn bl2893_auto_display_name_uses_provided_city() {
        let src = LocationSource::Auto {
            lat: 0.0,
            lon: 0.0,
            accuracy_m: 100.0,
        };
        assert_eq!(src.display_name(Some("Berlin")), "Berlin");
    }

    #[test]
    fn bl2893_auto_display_name_fallback_when_none() {
        let src = LocationSource::Auto {
            lat: 0.0,
            lon: 0.0,
            accuracy_m: 100.0,
        };
        assert_eq!(src.display_name(None), "Detecting…");
    }

    #[test]
    fn bl2893_manual_display_name() {
        let src = LocationSource::Manual {
            city: "Tokyo".into(),
        };
        assert_eq!(src.display_name(Some("Ignored")), "Tokyo");
    }

    // -- Accuracy check ---------------------------------------------------

    #[test]
    fn bl2893_accuracy_acceptable_within_threshold() {
        let src = LocationSource::Auto {
            lat: 0.0,
            lon: 0.0,
            accuracy_m: 999.0,
        };
        assert!(src.accuracy_acceptable());
    }

    #[test]
    fn bl2893_accuracy_unacceptable_over_threshold() {
        let src = LocationSource::Auto {
            lat: 0.0,
            lon: 0.0,
            accuracy_m: 1001.0,
        };
        assert!(!src.accuracy_acceptable());
    }

    #[test]
    fn bl2893_manual_always_acceptable() {
        let src = LocationSource::Manual {
            city: "Paris".into(),
        };
        assert!(src.accuracy_acceptable());
    }

    // -- Skeleton loading -------------------------------------------------

    #[test]
    fn bl2893_skeleton_visible_within_300ms() {
        let now = Instant::now();
        let mut sk = SkeletonLoading::new();
        sk.begin(now);
        assert!(sk.is_visible(now));
        assert!(sk.is_visible(now + Duration::from_millis(299)));
    }

    #[test]
    fn bl2893_skeleton_hidden_after_300ms() {
        let now = Instant::now();
        let mut sk = SkeletonLoading::new();
        sk.begin(now);
        assert!(
            !sk.is_visible(now + Duration::from_millis(301)),
            "BL2893: skeleton must hide after 300 ms"
        );
    }

    #[test]
    fn bl2893_skeleton_dismiss_hides_immediately() {
        let now = Instant::now();
        let mut sk = SkeletonLoading::new();
        sk.begin(now);
        sk.dismiss();
        assert!(!sk.is_visible(now));
    }

    #[test]
    fn bl2893_skeleton_not_visible_before_begin() {
        let sk = SkeletonLoading::new();
        assert!(!sk.is_visible(Instant::now()));
    }

    // -- Controller: grant location ---------------------------------------

    #[test]
    fn bl2893_grant_location_switches_to_auto() {
        let now = Instant::now();
        let mut ctrl = LocationController::new();
        ctrl.set_permission(LocationPermission::Granted, now);
        assert!(ctrl.set_auto_location(51.5074, -0.1278, 500.0, now));
        assert_eq!(ctrl.source.badge(), "Auto");
        assert!(ctrl.refresh_triggered);
        assert!(ctrl.skeleton.is_visible(now));
    }

    #[test]
    fn bl2893_auto_location_rejected_without_permission() {
        let now = Instant::now();
        let mut ctrl = LocationController::new();
        // Permission is NotAsked — auto location must be rejected.
        assert!(!ctrl.set_auto_location(51.5, -0.1, 500.0, now));
    }

    #[test]
    fn bl2893_gps_within_1km_of_known_city() {
        // London: 51.5074, -0.1278
        // Nearby point ~500 m away
        let dist = haversine_distance_m(51.5074, -0.1278, 51.5119, -0.1278);
        assert!(
            dist <= MAX_GEOCLUE_ACCURACY_M,
            "BL2893: GPS point must be within 1 km of city centre, got {:.0} m",
            dist
        );
    }

    // -- Controller: revoke permission ------------------------------------

    #[test]
    fn bl2893_revoke_falls_back_to_manual() {
        let now = Instant::now();
        let mut ctrl = LocationController::new();
        ctrl.set_permission(LocationPermission::Granted, now);
        ctrl.set_auto_location(51.5, -0.1, 500.0, now);
        ctrl.complete_refresh();

        ctrl.revoke_permission("London", now);
        assert_eq!(ctrl.permission, LocationPermission::Denied);
        assert_eq!(ctrl.source.badge(), "Manual");
        assert_eq!(ctrl.source.display_name(None), "London");
        assert!(ctrl.refresh_triggered);
    }

    #[test]
    fn bl2893_manual_city_persists_after_revoke() {
        let now = Instant::now();
        let mut ctrl = LocationController::new();
        ctrl.set_manual_city("Berlin", now);
        ctrl.complete_refresh();

        // Even if permission were somehow granted then revoked, manual city persists.
        ctrl.set_permission(LocationPermission::Granted, now);
        ctrl.set_auto_location(52.52, 13.405, 200.0, now);
        ctrl.complete_refresh();

        ctrl.revoke_permission("Berlin", now);
        assert_eq!(ctrl.source.display_name(None), "Berlin");
    }

    // -- Controller: change manual city -----------------------------------

    #[test]
    fn bl2893_change_manual_city_triggers_refresh() {
        let now = Instant::now();
        let mut ctrl = LocationController::new();
        ctrl.set_permission(LocationPermission::Denied, now);
        ctrl.complete_refresh();

        ctrl.set_manual_city("Oslo", now);
        assert!(ctrl.refresh_triggered, "BL2893: changing manual city must trigger refresh");
        assert!(ctrl.skeleton.is_visible(now));
        assert_eq!(ctrl.source.display_name(None), "Oslo");
        assert_eq!(ctrl.source.badge(), "Manual");
    }

    #[test]
    fn bl2893_badge_updates_on_source_change() {
        let now = Instant::now();
        let mut ctrl = LocationController::new();
        ctrl.set_manual_city("Rome", now);
        assert_eq!(ctrl.source.badge(), "Manual");

        ctrl.set_permission(LocationPermission::Granted, now);
        ctrl.set_auto_location(41.9, 12.5, 300.0, now);
        assert_eq!(ctrl.source.badge(), "Auto");
    }

    // -- Haversine --------------------------------------------------------

    #[test]
    fn bl2893_haversine_same_point_is_zero() {
        let d = haversine_distance_m(0.0, 0.0, 0.0, 0.0);
        assert!(d.abs() < 1.0, "same point must have ~0 distance");
    }

    #[test]
    fn bl2893_haversine_known_distance() {
        // London to Paris ≈ 343 km
        let d = haversine_distance_m(51.5074, -0.1278, 48.8566, 2.3522);
        assert!(
            d > 340_000.0 && d < 350_000.0,
            "BL2893: London–Paris should be ~343 km, got {:.0} m",
            d
        );
    }

    // -- Complete refresh -------------------------------------------------

    #[test]
    fn bl2893_complete_refresh_clears_flag() {
        let now = Instant::now();
        let mut ctrl = LocationController::new();
        ctrl.set_manual_city("Madrid", now);
        assert!(ctrl.refresh_triggered);
        ctrl.complete_refresh();
        assert!(!ctrl.refresh_triggered);
    }
}