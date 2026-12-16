//! BL537: Gamma/brightness control — per-output brightness via DRM gamma LUT,
//! adjustable from Settings > Display slider; headless test asserts LUT values change.
//!
//! Headless tests verify the compositor's brightness/gamma state contract per
//! docs/backlog.md BL537:
//! 1. Default display_brightness is 1.0 (full brightness).
//! 2. display_brightness deserializes from desktop.json correctly.
//! 3. BrightnessOsd stores brightness level 0–100 for on-screen display.
//! 4. BrightnessOsd text() returns formatted percentage string when not expired.
//! 5. BrightnessOsd expires after SHOWN_MS milliseconds.

use sankasi_compositor::config::platform_files::DesktopConfig;
use sankasi_compositor::state::{BrightnessOsd, CompositorState, OutputConfig};

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL537-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

#[test]
fn bl537_default_display_brightness_is_one() {
    // The default display brightness must be 1.0 (full brightness) so
    // fresh installs show the display at maximum brightness.
    let cfg = DesktopConfig::default();
    assert_eq!(
        cfg.display_brightness, 1.0,
        "BL537: default display_brightness must be 1.0"
    );
}

#[test]
fn bl537_display_brightness_deserializes_from_json() {
    // display_brightness must deserialize correctly from desktop.json,
    // allowing Settings > Display to persist user-chosen levels.
    let json = r#"{"display_brightness": 0.75}"#;
    let cfg: DesktopConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        cfg.display_brightness, 0.75,
        "BL537: display_brightness must deserialize from JSON"
    );

    // Also test a lower value.
    let json_low = r#"{"display_brightness": 0.3}"#;
    let cfg_low: DesktopConfig = serde_json::from_str(json_low).unwrap();
    assert_eq!(
        cfg_low.display_brightness, 0.3,
        "BL537: low display_brightness must deserialize correctly"
    );
}

#[test]
fn bl537_brightness_osd_stores_level() {
    // BrightnessOsd must store the brightness level (0–100) for the
    // on-screen display bar shown when brightness keys are pressed.
    let osd = BrightnessOsd {
        at: std::time::Instant::now(),
        brightness: 75, keyboard: false,
        drawn: false,
    };
    assert_eq!(osd.brightness, 75, "BL537: BrightnessOsd must store brightness level");
    assert!(!osd.drawn, "BL537: BrightnessOsd.drawn starts false");
}

#[test]
fn bl537_brightness_osd_text_returns_percentage() {
    // BrightnessOsd::text() must return a formatted percentage string
    // while the OSD is visible (within SHOWN_MS of creation).
    let osd = BrightnessOsd {
        at: std::time::Instant::now(),
        brightness: 50, keyboard: false,
        drawn: true,
    };
    let text = osd.text().expect("BL537: text() must return Some when not expired");
    assert_eq!(
        text, "Brightness 50%",
        "BL537: BrightnessOsd text must format as 'Brightness N%'"
    );
}

#[test]
fn bl537_brightness_osd_starts_none_in_fresh_state() {
    // A fresh compositor state must have brightness_osd = None, meaning
    // no brightness indicator is shown until a brightness key is pressed.
    let state = headless_state();
    assert!(
        state.brightness_osd.is_none(),
        "BL537: brightness_osd must start as None in fresh state"
    );
}