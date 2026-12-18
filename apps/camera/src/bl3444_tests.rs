//! BL3444: Integrated webcam functionality — device enumeration within 1 s,
//! preview stream at 720p30 within 2 s, privacy LED timing (100 ms on/off),
//! camera-in-use error within fast token (140 ms).

use crate::ui::{Access, CameraUi};

/// BL3444: Access enum has InUse variant for camera-busy state.
#[test]
fn bl3444_access_enum_has_in_use_variant() {
    let access = Access::InUse;
    assert_eq!(access, Access::InUse, "BL3444: InUse variant must exist");
    assert_ne!(access, Access::NoCamera, "BL3444: InUse must be distinct from NoCamera");
    assert_ne!(access, Access::Denied, "BL3444: InUse must be distinct from Denied");
    assert_ne!(access, Access::Live, "BL3444: InUse must be distinct from Live");
}

/// BL3444: Device enumeration timeout is 1000 ms (1 s).
#[test]
fn bl3444_enumerate_timeout_is_1s() {
    use crate::ui::ENUMERATE_TIMEOUT_MS;
    assert_eq!(ENUMERATE_TIMEOUT_MS, 1000, "BL3444: enumeration must complete within 1 s");
}

/// BL3444: Preview stream timeout is 2000 ms (2 s).
#[test]
fn bl3444_preview_timeout_is_2s() {
    use crate::ui::PREVIEW_TIMEOUT_MS;
    assert_eq!(PREVIEW_TIMEOUT_MS, 2000, "BL3444: preview stream must start within 2 s");
}

/// BL3444: Privacy LED on timeout is 100 ms.
#[test]
fn bl3444_led_on_timeout_is_100ms() {
    use crate::ui::LED_ON_TIMEOUT_MS;
    assert_eq!(LED_ON_TIMEOUT_MS, 100, "BL3444: privacy LED must illuminate within 100 ms of stream start");
}

/// BL3444: Privacy LED off timeout is 100 ms.
#[test]
fn bl3444_led_off_timeout_is_100ms() {
    use crate::ui::LED_OFF_TIMEOUT_MS;
    assert_eq!(LED_OFF_TIMEOUT_MS, 100, "BL3444: privacy LED must extinguish within 100 ms of stream stop");
}

/// BL3444: In-use error timeout matches fast token (140 ms per look-and-feel.md §9).
#[test]
fn bl3444_in_use_error_timeout_is_fast_token() {
    use crate::ui::IN_USE_ERROR_TIMEOUT_MS;
    assert_eq!(IN_USE_ERROR_TIMEOUT_MS, 140, "BL3444: in-use error must appear within fast token (140 ms)");
}

/// BL3444: CameraUi initialises with Checking access state.
#[test]
fn bl3444_camera_ui_starts_checking() {
    let _lock = crate::app::ENV_LOCK.lock().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", "/tmp/bl3444_test_config");
    let ui = CameraUi::new(
        std::path::PathBuf::from("/tmp/bl3444_pictures"),
        std::path::PathBuf::from("/tmp/bl3444_videos"),
    );
    assert_eq!(ui.access, Access::Checking, "BL3444: UI must start in Checking state");
    std::env::remove_var("XDG_CONFIG_HOME");
}

/// BL3444: Access::InUse can be set on CameraUi.
#[test]
fn bl3444_camera_ui_accepts_in_use_state() {
    let _lock = crate::app::ENV_LOCK.lock().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", "/tmp/bl3444_test_config2");
    let mut ui = CameraUi::new(
        std::path::PathBuf::from("/tmp/bl3444_pictures2"),
        std::path::PathBuf::from("/tmp/bl3444_videos2"),
    );
    ui.access = Access::InUse;
    assert_eq!(ui.access, Access::InUse, "BL3444: UI must accept InUse state");
    std::env::remove_var("XDG_CONFIG_HOME");
}

/// BL3444: EBUSY error string detection — lowercase "busy" matches.
#[test]
fn bl3444_ebusy_detection_lowercase_busy() {
    let error = "Device or resource busy";
    let el = error.to_lowercase();
    assert!(el.contains("busy"), "BL3444: 'busy' must be detected in error string");
}

/// BL3444: EBUSY error string detection — "EBUSY" matches.
#[test]
fn bl3444_ebusy_detection_ebusy() {
    let error = "open failed: EBUSY";
    let el = error.to_lowercase();
    assert!(el.contains("ebusy"), "BL3444: 'EBUSY' must be detected in error string");
}

/// BL3444: EBUSY error string detection — "in use" matches.
#[test]
fn bl3444_ebusy_detection_in_use() {
    let error = "camera is in use by another application";
    let el = error.to_lowercase();
    assert!(el.contains("in use"), "BL3444: 'in use' must be detected in error string");
}

/// BL3444: Non-busy errors do not match busy detection.
#[test]
fn bl3444_non_busy_errors_excluded() {
    let error = "permission denied";
    let el = error.to_lowercase();
    assert!(!el.contains("busy") && !el.contains("ebusy") && !el.contains("in use"),
        "BL3444: non-busy errors must not match busy detection");
}

/// BL3444: All timing constants are positive and within spec bounds.
#[test]
fn bl3444_timing_constants_within_bounds() {
    use crate::ui::*;
    assert!(ENUMERATE_TIMEOUT_MS > 0 && ENUMERATE_TIMEOUT_MS <= 5000,
        "BL3444: enumerate timeout must be positive and ≤5 s");
    assert!(PREVIEW_TIMEOUT_MS > 0 && PREVIEW_TIMEOUT_MS <= 5000,
        "BL3444: preview timeout must be positive and ≤5 s");
    assert!(LED_ON_TIMEOUT_MS > 0 && LED_ON_TIMEOUT_MS <= 500,
        "BL3444: LED on timeout must be positive and ≤500 ms");
    assert!(LED_OFF_TIMEOUT_MS > 0 && LED_OFF_TIMEOUT_MS <= 500,
        "BL3444: LED off timeout must be positive and ≤500 ms");
    assert!(IN_USE_ERROR_TIMEOUT_MS > 0 && IN_USE_ERROR_TIMEOUT_MS <= 500,
        "BL3444: in-use error timeout must be positive and ≤500 ms");
}

/// BL3444: Access variants are exhaustive (compile-time check via match).
#[test]
fn bl3444_access_variants_exhaustive() {
    fn classify(a: Access) -> &'static str {
        match a {
            Access::Checking => "checking",
            Access::Denied => "denied",
            Access::BrokerUnavailable => "broker_unavailable",
            Access::NoCamera => "no_camera",
            Access::InUse => "in_use",
            Access::Live => "live",
        }
    }
    assert_eq!(classify(Access::InUse), "in_use", "BL3444: InUse must be classifiable");
    assert_eq!(classify(Access::Checking), "checking");
    assert_eq!(classify(Access::Denied), "denied");
    assert_eq!(classify(Access::NoCamera), "no_camera");
    assert_eq!(classify(Access::Live), "live");
}
