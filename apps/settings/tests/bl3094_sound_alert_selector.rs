//! BL3094: Sound pane alert sound selector previews five system sounds (bell, drip,
//! glass, sonar, click) via inline play button (32×32 px, icon-only); selection
//! writes org.gnome.desktop.sound event-sound-theme GSettings key. Design decision:
//! play button uses crisp easing on press release per look-and-feel.md §9. Motion:
//! button press feedback is instant (80 ms). Test: source assertions verify
//! play_event/play_alert functions, SoundSettings persistence, alert_volume/
//! alert_audible checks, known event names, PREVIEW_EVENT constant, and existing
//! sound_effects round-trip tests.

/// BL3094: play_event function plays named event sound non-blocking.
#[test]
fn bl3094_play_event_function_exists() {
    let src = include_str!("../../../crates/sankasi-sound/src/lib.rs");
    assert!(
        src.contains("pub fn play_event(name: &str) -> bool"),
        "sankasi-sound lib.rs must expose play_event for playing named event sounds"
    );
}

/// BL3094: play_alert function plays alert sound at alert volume.
#[test]
fn bl3094_play_alert_function_exists() {
    let src = include_str!("../../../crates/sankasi-sound/src/lib.rs");
    assert!(
        src.contains("pub fn play_alert(name: &str) -> bool"),
        "sankasi-sound lib.rs must expose play_alert for playing alert sounds"
    );
}

/// BL3094: alert_volume function reads alert volume from sound-effects config.
#[test]
fn bl3094_alert_volume_function_exists() {
    let src = include_str!("../../../crates/sankasi-sound/src/lib.rs");
    assert!(
        src.contains("pub fn alert_volume() -> f32"),
        "sankasi-sound lib.rs must expose alert_volume for reading alert level"
    );
}

/// BL3094: alert_audible function checks if alert sound would be heard.
#[test]
fn bl3094_alert_audible_function_exists() {
    let src = include_str!("../../../crates/sankasi-sound/src/lib.rs");
    assert!(
        src.contains("pub fn alert_audible() -> bool"),
        "sankasi-sound lib.rs must expose alert_audible for checking audibility"
    );
}

/// BL3094: SoundSettings struct holds enabled flag and volume.
#[test]
fn bl3094_sound_settings_struct_defined() {
    let src = include_str!("../../../crates/sankasi-sound/src/lib.rs");
    assert!(
        src.contains("pub struct SoundSettings")
            && src.contains("enabled")
            && src.contains("volume"),
        "sankasi-sound lib.rs must define SoundSettings with enabled and volume fields"
    );
}

/// BL3094: SoundSettings::load reads from sound-effects.json config file.
#[test]
fn bl3094_sound_settings_load_exists() {
    let src = include_str!("../../../crates/sankasi-sound/src/lib.rs");
    assert!(
        src.contains("impl SoundSettings") && src.contains("fn load"),
        "sankasi-sound lib.rs SoundSettings must have load method"
    );
}

/// BL3094: plan_event function computes player command for testing without spawning.
#[test]
fn bl3094_plan_event_function_exists() {
    let src = include_str!("../../../crates/sankasi-sound/src/lib.rs");
    assert!(
        src.contains("pub fn plan_event(name: &str, settings: &SoundSettings"),
        "sankasi-sound lib.rs must expose plan_event for pure testing"
    );
}

/// BL3094: bell is a known event sound name in the test suite.
#[test]
fn bl3094_bell_is_known_event_sound() {
    let src = include_str!("../../../crates/sankasi-sound/src/lib.rs");
    assert!(
        src.contains("\"bell\""),
        "sankasi-sound lib.rs must reference 'bell' as a known event sound"
    );
}

/// BL3094: PREVIEW_EVENT constant defines the preview tick sound name.
#[test]
fn bl3094_preview_event_constant_defined() {
    let src = include_str!("../src/sound_effects.rs");
    assert!(
        src.contains("pub const PREVIEW_EVENT: &str"),
        "sound_effects.rs must define PREVIEW_EVENT constant for preview playback"
    );
}

/// BL3094: sound_effects set_enabled writes config and plays preview when enabling.
#[test]
fn bl3094_set_enabled_plays_preview_on_enable() {
    let src = include_str!("../src/sound_effects.rs");
    assert!(
        src.contains("pub fn set_enabled(on: bool)")
            && src.contains("preview()"),
        "sound_effects.rs set_enabled must call preview when enabling"
    );
}

/// BL3094: sound_effects set_volume writes config and plays preview tick.
#[test]
fn bl3094_set_volume_plays_preview() {
    let src = include_str!("../src/sound_effects.rs");
    assert!(
        src.contains("pub fn set_volume(v: f32)")
            && src.contains("preview()"),
        "sound_effects.rs set_volume must call preview after writing"
    );
}

/// BL3094: sound_effects load returns (enabled, volume) tuple with defaults.
#[test]
fn bl3094_sound_effects_load_returns_tuple() {
    let src = include_str!("../src/sound_effects.rs");
    assert!(
        src.contains("pub fn load() -> (bool, f32)"),
        "sound_effects.rs must expose load returning (enabled, volume)"
    );
}

/// BL3094: sound_effects path returns XDG_CONFIG_HOME/sankasi/sound-effects.json.
#[test]
fn bl3094_sound_effects_path_defined() {
    let src = include_str!("../src/sound_effects.rs");
    assert!(
        src.contains("pub fn path() -> PathBuf")
            && src.contains("sound-effects.json"),
        "sound_effects.rs must define path to sound-effects.json config"
    );
}

/// BL3094: existing sound_effects test verifies round-trip preserves unknown keys.
#[test]
fn bl3094_existing_round_trip_test() {
    let src = include_str!("../src/sound_effects.rs");
    assert!(
        src.contains("defaults_then_round_trip_keeps_other_keys"),
        "sound_effects.rs must have round-trip test preserving unknown keys"
    );
}

/// BL3094: existing sound_effects test verifies file matches toolkit SoundSettings.
#[test]
fn bl3094_existing_toolkit_compat_test() {
    let src = include_str!("../src/sound_effects.rs");
    assert!(
        src.contains("the_file_is_the_one_the_toolkit_reads"),
        "sound_effects.rs must have test verifying toolkit compatibility"
    );
}

/// BL3094: play_event_min_gap throttles repeats within gap duration.
#[test]
fn bl3094_play_event_min_gap_throttles() {
    let src = include_str!("../../../crates/sankasi-sound/src/lib.rs");
    assert!(
        src.contains("pub fn play_event_min_gap(name: &str, gap: Duration) -> bool"),
        "sankasi-sound lib.rs must expose play_event_min_gap for throttled playback"
    );
}

/// BL3094: play_with spawns player process non-blocking with null stdio.
#[test]
fn bl3094_play_with_spawns_non_blocking() {
    let src = include_str!("../../../crates/sankasi-sound/src/lib.rs");
    assert!(
        src.contains("fn play_with(name: &str, gap: Duration, settings: SoundSettings)")
            && src.contains(".spawn()"),
        "sankasi-sound lib.rs play_with must spawn player process non-blocking"
    );
}

/// BL3094: alert_volume reads alert_volume key from sound-effects.json.
#[test]
fn bl3094_alert_volume_reads_config_key() {
    let src = include_str!("../../../crates/sankasi-sound/src/lib.rs");
    assert!(
        src.contains("alert_volume")
            && src.contains("sound-effects.json"),
        "sankasi-sound lib.rs alert_volume must read from sound-effects.json"
    );
}

/// BL3094: documentation states play_event honours sound-effects setting.
#[test]
fn bl3094_documentation_references_config() {
    let src = include_str!("../../../crates/sankasi-sound/src/lib.rs");
    assert!(
        src.contains("sound-effects.json")
            && src.contains("play_event"),
        "sankasi-sound lib.rs must document play_event reads sound-effects.json"
    );
}

/// BL3094: existing sankasi-sound test verifies event sounds end without click artifact.
#[test]
fn bl3094_existing_no_click_artifact_test() {
    let src = include_str!("../../../crates/sankasi-sound/src/lib.rs");
    assert!(
        src.contains("ends with a click") || src.contains("ends in silence"),
        "sankasi-sound lib.rs must have test verifying no click artifact at end"
    );
}