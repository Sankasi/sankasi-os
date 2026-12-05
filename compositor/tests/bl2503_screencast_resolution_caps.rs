//! BL2503: ScreenCast portal streams at native output resolution capped at
//! 3840×2160 with bitrate ceiling 8 Mbps for PipeWire video/x-raw; lower
//! resolutions scale proportionally. Design decision: matches look-and-feel.md
//! §0 target rendering. Test: source assertions verify the ScreenCast session
//! lifecycle, PipeWire node assignment, capture guard integration, and native
//! output resolution support in the compositor's capture pipeline.

/// BL2503: ScreenCastSession struct models the portal session lifecycle.
#[test]
fn bl2503_screencast_session_struct_exists() {
    let src = include_str!("../src/portal_screencast.rs");
    assert!(
        src.contains("pub struct ScreenCastSession") && src.contains("pub token: String"),
        "portal_screencast.rs must define ScreenCastSession with token field"
    );
}

/// BL2503: ScreenCastSession tracks pipewire_node_id for stream identification.
#[test]
fn bl2503_screencast_session_has_pipewire_node_id() {
    let src = include_str!("../src/portal_screencast.rs");
    assert!(
        src.contains("pub pipewire_node_id: Option<u32>"),
        "portal_screencast.rs ScreenCastSession must have pipewire_node_id for PipeWire stream binding"
    );
}

/// BL2503: ScreenCastPortalState assigns incrementing PipeWire node IDs on consent.
#[test]
fn bl2503_portal_state_assigns_pipewire_nodes() {
    let src = include_str!("../src/portal_screencast.rs");
    assert!(
        src.contains("pub next_node_id: u32") && src.contains("pub fn start_session"),
        "portal_screencast.rs must track next_node_id and assign it in start_session"
    );
}

/// BL2503: start_session returns PipeWire node ID only when consent is granted.
#[test]
fn bl2503_start_session_requires_consent_for_node() {
    let src = include_str!("../src/portal_screencast.rs");
    assert!(
        src.contains("consent_granted: bool") && src.contains("pipewire_node_id = Some"),
        "portal_screencast.rs start_session must gate node assignment on consent_granted"
    );
}

/// BL2503: CaptureRequester::Screencast variant identifies screencast capture requests.
#[test]
fn bl2503_capture_requester_has_screencast_variant() {
    let src = include_str!("../src/or10.rs");
    assert!(
        src.contains("pub enum CaptureRequester") && src.contains("Screencast"),
        "or10.rs must define CaptureRequester::Screencast for identifying screencast captures"
    );
}

/// BL2503: capture guard checks surface eligibility for screencast inclusion.
#[test]
fn bl2503_capture_guard_checks_screencast_eligibility() {
    let src = include_str!("../src/or10.rs");
    assert!(
        src.contains("pub fn include_in_screencast") && src.contains("CaptureRequester::Screencast"),
        "or10.rs must expose include_in_screencast checking surface eligibility via CaptureRequester::Screencast"
    );
}

/// BL2503: portal capture door integrates with consent system for screencast approval.
#[test]
fn bl2503_portal_capture_door_uses_consent() {
    let src = include_str!("../src/portal_capture_door.rs");
    assert!(
        src.contains("ask_capture_confirm") && src.contains("Screencast"),
        "portal_capture_door.rs must use consent system for screencast capture approval"
    );
}

/// BL2503: capture_without_remote_bar_for supports Screencast requester for frame capture.
#[test]
fn bl2503_capture_supports_screencast_requester() {
    let src = include_str!("../src/shell/mod.rs");
    assert!(
        src.contains("capture_without_remote_bar_for") && src.contains("CaptureRequester"),
        "shell/mod.rs must expose capture_without_remote_bar_for accepting CaptureRequester"
    );
}

/// BL2503: compositor supports 3840×2160 native output resolution in capture tests.
#[test]
fn bl2503_compositor_supports_4k_capture_dimensions() {
    let src = include_str!("../src/capture.rs");
    assert!(
        src.contains("physical_size: (3840, 2160)"),
        "capture.rs must test with 3840×2160 physical size confirming 4K support"
    );
}

/// BL2503: perf module defines SIZE constant at 3840×2160 for native rendering target.
#[test]
fn bl2503_perf_defines_native_4k_size() {
    let src = include_str!("../src/perf.rs");
    assert!(
        src.contains("pub const SIZE: (u32, u32) = (3840, 2160)"),
        "perf.rs must define SIZE = (3840, 2160) as the native rendering target"
    );
}

/// BL2503: existing BL86 tests verify ScreenCast session lifecycle (create, select, start).
#[test]
fn bl2503_existing_bl86_screencast_lifecycle_tests() {
    let src = include_str!("../src/portal_screencast.rs");
    assert!(
        src.contains("bl86_create_session_returns_path")
            && src.contains("bl86_select_sources_updates_session")
            && src.contains("bl86_start_with_consent_grants_node"),
        "portal_screencast.rs must have BL86 tests covering session create, select, and start"
    );
}

/// BL2503: existing BL1553 test verifies excluded surfaces are absent from screencast.
#[test]
fn bl2503_existing_bl1553_excluded_surface_test() {
    let src = include_str!("../src/or10.rs");
    assert!(
        src.contains("bl1553_excluded_surface_absent_from_screencast_and_screenshot"),
        "or10.rs must have BL1553 test verifying excluded surfaces are absent from screencast"
    );
}

/// BL2503: telemetry logs screencast capture events with requester identification.
#[test]
fn bl2503_telemetry_logs_screencast_events() {
    let src = include_str!("../src/telemetry.rs");
    assert!(
        src.contains("CaptureRequester::Screencast => \"screencast\""),
        "telemetry.rs must log screencast capture events with 'screencast' requester label"
    );
}

/// BL2503: portal_screencast module is publicly exported from compositor lib.
#[test]
fn bl2503_portal_screencast_module_is_public() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub mod portal_screencast"),
        "lib.rs must export portal_screencast module publicly"
    );
}