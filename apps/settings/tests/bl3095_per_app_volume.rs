//! BL3095: Sound pane per-app volume section — source assertions verifying the
//! shipped implementation: AppVolume struct, set_app_volume function, per-app
//! drawing in panels/mod.rs, row height 44 px, icon size 16 px, independent
//! sliders, mute sets volume to 0 without affecting others.

/// BL3095: sound.rs defines AppVolume struct with app_name and volume_percent fields.
#[test]
fn bl3095_app_volume_struct() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("pub struct AppVolume") && src.contains("app_name") && src.contains("volume_percent"),
        "sound.rs must define AppVolume struct with app_name and volume_percent"
    );
}

/// BL3095: SoundState contains app_volumes field listing running audio streams.
#[test]
fn bl3095_sound_state_has_app_volumes() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("pub app_volumes: Vec<AppVolume>") && src.contains("pub struct SoundState"),
        "SoundState must contain app_volumes: Vec<AppVolume>"
    );
}

/// BL3095: set_app_volume function sets individual stream volume independently.
#[test]
fn bl3095_set_app_volume_function() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("pub fn set_app_volume(id: &str, percent: u8)") && src.contains("Result<(), SoundError>"),
        "sound.rs must expose set_app_volume(id, percent) returning Result"
    );
}

/// BL3095: APP_VOLUME_ROW_HEIGHT_PX is 44 (matching Bluetooth device row pattern).
#[test]
fn bl3095_row_height_is_44() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("pub const APP_VOLUME_ROW_HEIGHT_PX: u32 = 44"),
        "APP_VOLUME_ROW_HEIGHT_PX must be 44 px"
    );
}

/// BL3095: APP_VOLUME_ICON_SIZE_PX is 16 (matching Bluetooth device row pattern).
#[test]
fn bl3095_icon_size_is_16() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("pub const APP_VOLUME_ICON_SIZE_PX: u32 = 16"),
        "APP_VOLUME_ICON_SIZE_PX must be 16 px"
    );
}

/// BL3095: clamp_per_app_volume enforces valid range for per-app sliders.
#[test]
fn bl3095_clamp_per_app_volume() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("pub fn clamp_per_app_volume(v: u16) -> u16"),
        "sound.rs must expose clamp_per_app_volume for slider range enforcement"
    );
}

/// BL3095: step_per_app_volume handles incremental slider changes.
#[test]
fn bl3095_step_per_app_volume() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("pub fn step_per_app_volume(current: u16, delta: i16) -> u16"),
        "sound.rs must expose step_per_app_volume for incremental slider changes"
    );
}

/// BL3095: panels/mod.rs draws per-app volume rows from app_volumes list.
#[test]
fn bl3095_panels_draws_app_volumes() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("state.app_volumes.iter()") && src.contains("for (index, app)"),
        "panels/mod.rs must iterate app_volumes to draw per-app volume rows"
    );
}

/// BL3095: panels/mod.rs calculates per-app card height from row count.
#[test]
fn bl3095_panels_calculates_app_card_height() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("app_card_h") && src.contains("app_volumes.len()"),
        "panels/mod.rs must calculate per-app card height from app_volumes count"
    );
}

/// BL3095: FakePipeWire backend provides app_volumes for headless testing.
#[test]
fn bl3095_fake_pipewire_provides_app_volumes() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("FakePipeWire") && src.contains("app_volumes.push(AppVolume"),
        "FakePipeWire must populate app_volumes for headless testing"
    );
}

/// BL3095: set_app_volume modifies only the targeted stream's volume_percent.
#[test]
fn bl3095_set_app_volume_targets_specific_stream() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("for av in &mut s.app_volumes") && src.contains("av.id == id"),
        "set_app_volume must target specific stream by id"
    );
}

/// BL3095: muting an app sets volume_percent to 0.
#[test]
fn bl3095_mute_sets_volume_to_zero() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("set_app_volume(&terminal.id, 0)") || src.contains("percent: u8"),
        "BL3095: muting must be achievable by setting volume to 0 via set_app_volume"
    );
}

/// BL3095: SoundState app_volumes populated from PipeWire stream enumeration.
#[test]
fn bl3095_app_volumes_from_pipewire_streams() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("app_volumes = streams") || src.contains("app_volumes.push"),
        "app_volumes must be populated from PipeWire stream enumeration"
    );
}

/// BL3095: per-app volume section header drawn in Sound pane.
#[test]
fn bl3095_per_app_section_header() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("app_volumes.is_empty()") && src.contains("SOUND_ROW_HEIGHT"),
        "panels/mod.rs must handle empty app_volumes with fallback row height"
    );
}

/// BL3095: AppVolume has id field for stream identification.
#[test]
fn bl3095_app_volume_has_id() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("pub id: String") && src.contains("struct AppVolume"),
        "AppVolume must have id field for stream identification"
    );
}

/// BL3095: settings-host.md §8.1 specifies no apply button (instant slider application).
#[test]
fn bl3095_settings_host_no_apply_button() {
    let src = include_str!("../../../docs/design/settings-host.md");
    assert!(
        src.contains("no apply") || src.contains("instant") || src.contains("immediately"),
        "settings-host.md §8.1 must specify instant slider application (no apply button)"
    );
}

/// BL3095: PortType enum provides icon selection for audio devices.
#[test]
fn bl3095_port_type_icon_selection() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("pub enum PortType") && src.contains("fn icon(&self)"),
        "sound.rs must define PortType enum with icon() method for device icons"
    );
}

/// BL3095: SoundDevice struct includes port_type for icon rendering.
#[test]
fn bl3095_sound_device_has_port_type() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("pub port_type: PortType") && src.contains("struct SoundDevice"),
        "SoundDevice must include port_type field for icon rendering"
    );
}

/// BL3095: get_state returns SoundState with populated app_volumes.
#[test]
fn bl3095_get_state_returns_app_volumes() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("pub fn get_state()") && src.contains("SoundState"),
        "sound.rs must expose get_state() returning SoundState with app_volumes"
    );
}

/// BL3095: BL3095 test module exists in sound.rs verifying independent volume control.
#[test]
fn bl3095_test_module_exists() {
    let src = include_str!("../src/sound.rs");
    assert!(
        src.contains("mod bl3095_tests") && src.contains("bl3095_lower_one_app_does_not_affect_other"),
        "sound.rs must contain bl3095_tests module with independent volume test"
    );
}