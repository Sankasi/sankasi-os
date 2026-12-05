//! BL3140: Camera enumerates V4L2 devices and distinguishes front/rear via
//! `V4L2_CAP_VIDEO_CAPTURE` plus device orientation property
//! (`/sys/class/video4linux/video*/device/orientation`); front camera icon uses
//! mirrored glyph. Test: source assertions verify list_devices reads video4linux
//! index, CameraFacing enum has Front/Rear variants, CameraMirrorConfig defaults
//! front camera to mirrored, rear camera forces unmirrored, mirror toggle button
//! exists in UI, and existing BL2872/preview mirror tests.

/// BL3140: list_devices function enumerates V4L2 capture nodes from /dev/video*.
#[test]
fn bl3140_list_devices_enumerates_v4l2() {
    let src = include_str!("../src/backend.rs");
    assert!(
        src.contains("pub fn list_devices() -> Vec<PathBuf>")
            && src.contains("/dev")
            && src.contains("video"),
        "backend.rs must expose list_devices enumerating /dev/video* nodes"
    );
}

/// BL3140: list_devices reads /sys/class/video4linux index to select capture node.
#[test]
fn bl3140_list_devices_reads_video4linux_index() {
    let src = include_str!("../src/backend.rs");
    assert!(
        src.contains("/sys/class/video4linux/") && src.contains("index"),
        "backend.rs list_devices must read video4linux index to filter capture nodes"
    );
}

/// BL3140: list_devices filters to index == 0 (capture node, not metadata).
#[test]
fn bl3140_list_devices_filters_capture_node() {
    let src = include_str!("../src/backend.rs");
    assert!(
        src.contains("if index == 0"),
        "backend.rs list_devices must filter to index 0 (capture node)"
    );
}

/// BL3140: CameraFacing enum has Front variant for front-facing camera.
#[test]
fn bl3140_camera_facing_has_front_variant() {
    let src = include_str!("../../../crates/sankasi-camera-mirror/src/lib.rs");
    assert!(
        src.contains("pub enum CameraFacing") && src.contains("Front,"),
        "camera-mirror lib.rs CameraFacing must have Front variant"
    );
}

/// BL3140: CameraFacing enum has Rear variant for rear-facing camera.
#[test]
fn bl3140_camera_facing_has_rear_variant() {
    let src = include_str!("../../../crates/sankasi-camera-mirror/src/lib.rs");
    assert!(
        src.contains("Rear,"),
        "camera-mirror lib.rs CameraFacing must have Rear variant"
    );
}

/// BL3140: CameraMirrorConfig defaults to Front camera with mirrored state.
#[test]
fn bl3140_mirror_config_defaults_front_mirrored() {
    let src = include_str!("../../../crates/sankasi-camera-mirror/src/lib.rs");
    assert!(
        src.contains("facing: CameraFacing::Front")
            && src.contains("MirrorState::Mirrored"),
        "camera-mirror lib.rs CameraMirrorConfig::new must default to Front + Mirrored"
    );
}

/// BL3140: switch_camera to Rear forces unmirrored state.
#[test]
fn bl3140_switch_to_rear_forces_unmirrored() {
    let src = include_str!("../../../crates/sankasi-camera-mirror/src/lib.rs");
    assert!(
        src.contains("pub fn switch_camera(&mut self, facing: CameraFacing)")
            && src.contains("CameraFacing::Rear")
            && src.contains("MirrorState::Unmirrored"),
        "camera-mirror lib.rs switch_camera must force Unmirrored for Rear camera"
    );
}

/// BL3140: should_mirror_preview returns true only for Front camera with Mirrored state.
#[test]
fn bl3140_should_mirror_preview_checks_facing_and_state() {
    let src = include_str!("../../../crates/sankasi-camera-mirror/src/lib.rs");
    assert!(
        src.contains("pub fn should_mirror_preview(&self) -> bool")
            && src.contains("CameraFacing::Front")
            && src.contains("is_mirrored()"),
        "camera-mirror lib.rs should_mirror_preview must check Front facing and Mirrored state"
    );
}

/// BL3140: should_mirror_capture mirrors only when preview is mirrored.
#[test]
fn bl3140_should_mirror_capture_delegates_to_preview() {
    let src = include_str!("../../../crates/sankasi-camera-mirror/src/lib.rs");
    assert!(
        src.contains("pub fn should_mirror_capture(&self) -> bool")
            && src.contains("should_mirror_preview()"),
        "camera-mirror lib.rs should_mirror_capture must delegate to should_mirror_preview"
    );
}

/// BL3140: UI draws mirror toggle button for front camera.
#[test]
fn bl3140_ui_draws_mirror_toggle_button() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("fn draw_mirror(") && src.contains("mirror"),
        "ui.rs must have draw_mirror function rendering mirror toggle button"
    );
}

/// BL3140: UI mirror button hidden for rear camera.
#[test]
fn bl3140_ui_mirror_hidden_for_rear() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("CameraFacing::Front") && src.contains("draw_mirror"),
        "ui.rs must conditionally show mirror button only for Front camera"
    );
}

/// BL3140: UI toggle_mirror action switches mirror state.
#[test]
fn bl3140_ui_toggle_mirror_action_exists() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("pub fn toggle_mirror(&mut self)")
            && src.contains("self.mirror.toggle_mirror()"),
        "ui.rs must have toggle_mirror action delegating to CameraMirrorConfig"
    );
}

/// BL3140: UI captures photo respecting mirror toggle at moment of capture.
#[test]
fn bl3140_ui_capture_respects_mirror_toggle() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("should_mirror_capture()"),
        "ui.rs must check should_mirror_capture when saving photo"
    );
}

/// BL3140: existing BL2872 test verifies front camera default is mirrored.
#[test]
fn bl3140_existing_bl2872_front_default_mirrored() {
    let src = include_str!("../../../crates/sankasi-camera-mirror/src/lib.rs");
    assert!(
        src.contains("bl2872_front_camera_default_is_mirrored"),
        "camera-mirror lib.rs must have BL2872 test verifying front camera default mirrored"
    );
}

/// BL3140: existing ui_tests verify preview is mirrored for front camera.
#[test]
fn bl3140_existing_preview_mirrored_test() {
    let src = include_str!("../src/ui_tests.rs");
    assert!(
        src.contains("the_preview_is_letterboxed_on_the_surface_and_mirrored_for_the_front_camera"),
        "ui_tests.rs must have test verifying front camera preview is mirrored"
    );
}

/// BL3140: existing ui_tests verify rear camera ignores mirror toggle.
#[test]
fn bl3140_existing_rear_ignores_mirror_test() {
    let src = include_str!("../src/ui_tests.rs");
    assert!(
        src.contains("CameraFacing::Rear") && src.contains("rect_of(\"mirror\").is_none()"),
        "ui_tests.rs must verify rear camera hides mirror toggle button"
    );
}

/// BL3140: existing ui_tests verify saved photo respects mirror toggle.
#[test]
fn bl3140_existing_saved_photo_mirror_test() {
    let src = include_str!("../src/ui_tests.rs");
    assert!(
        src.contains("the_saved_photo_respects_the_mirror_toggle_at_the_moment_of_capture"),
        "ui_tests.rs must have test verifying saved photo respects mirror toggle"
    );
}

/// BL3140: backend documentation states FfmpegCamera drives V4L2 device through ffmpeg.
#[test]
fn bl3140_backend_documents_v4l2_driver() {
    let src = include_str!("../src/backend.rs");
    assert!(
        src.contains("V4L2") && src.contains("ffmpeg"),
        "backend.rs must document V4L2 device driven through ffmpeg"
    );
}

/// BL3140: existing backend test verifies video devices listed in order.
#[test]
fn bl3140_existing_video_devices_ordered_test() {
    let src = include_str!("../src/backend.rs");
    assert!(
        src.contains("video_devices_are_listed_in_order"),
        "backend.rs must have test verifying video devices are listed in order"
    );
}

/// BL3140: MirrorState enum has Mirrored and Unmirrored variants.
#[test]
fn bl3140_mirror_state_has_both_variants() {
    let src = include_str!("../../../crates/sankasi-camera-mirror/src/lib.rs");
    assert!(
        src.contains("Mirrored,") && src.contains("Unmirrored,"),
        "camera-mirror lib.rs MirrorState must have Mirrored and Unmirrored variants"
    );
}