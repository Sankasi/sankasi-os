//! BL415: Golden-image tests for window shadows and rounded corners on the
//! CPU compositing path. Verifies that:
//!   1. A normal (non-maximized, non-fullscreen) window renders with rounded
//!      corners and a drop shadow derived from design tokens.
//!   2. A maximized window renders WITHOUT shadows or rounded corners.
//!   3. A fullscreen window renders WITHOUT shadows or rounded corners.
//!
//! Each test constructs a CompositorState with a single window, captures a
//! frame via shell::capture_screenshot(), and compares against a stored
//! golden PNG. Tolerance matches bl334_golden_image.rs (8 per channel,
//! max 5% bad pixels). Update with BL415_UPDATE_GOLDEN=1.

#![cfg(feature = "wayland")]

use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId, WindowState};
use sankasi_compositor::or10;

const W: u32 = 1920;
const H: u32 = 1080;
const TOLERANCE: u8 = 8;
const MAX_BAD_FRACTION: f64 = 0.05;

fn out() -> OutputConfig {
    OutputConfig {
        name: "BL415-SHADOW".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

fn golden_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
}

fn update_mode() -> bool {
    std::env::var("BL415_UPDATE_GOLDEN")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn save_golden(name: &str, frame: &[u8]) {
    let dir = golden_dir();
    std::fs::create_dir_all(&dir).expect("create golden dir");
    let path = dir.join(format!("{}.png", name));
    image::save_buffer(&path, frame, W, H, image::ColorType::Rgba8)
        .unwrap_or_else(|e| panic!("save golden {}: {}", name, e));
    eprintln!("UPDATED golden: {:?}", path);
}

fn load_golden(name: &str) -> Option<Vec<u8>> {
    let path = golden_dir().join(format!("{}.png", name));
    if !path.exists() {
        return None;
    }
    let img = image::open(&path).ok()?;
    Some(img.to_rgba8().into_raw())
}

fn compare_frames(actual: &[u8], expected: &[u8]) -> (usize, usize) {
    let len = actual.len().min(expected.len());
    let pixels = len / 4;
    let mut bad = 0usize;
    for i in 0..pixels {
        let idx = i * 4;
        let dr = (actual[idx] as i16 - expected[idx] as i16).unsigned_abs();
        let dg = (actual[idx + 1] as i16 - expected[idx + 1] as i16).unsigned_abs();
        let db = (actual[idx + 2] as i16 - expected[idx + 2] as i16).unsigned_abs();
        let da = (actual[idx + 3] as i16 - expected[idx + 3] as i16).unsigned_abs();
        if dr > TOLERANCE as u16
            || dg > TOLERANCE as u16
            || db > TOLERANCE as u16
            || da > TOLERANCE as u16
        {
            bad += 1;
        }
    }
    (bad, pixels)
}

fn assert_golden(name: &str, frame: &[u8]) {
    if update_mode() {
        save_golden(name, frame);
        return;
    }
    match load_golden(name) {
        Some(expected) => {
            let (bad, total) = compare_frames(frame, &expected);
            let frac = if total > 0 {
                bad as f64 / total as f64
            } else {
                0.0
            };
            assert!(
                frac <= MAX_BAD_FRACTION,
                "{}: {} / {} pixels ({:.2}%) exceed tolerance {} (max {:.2}%). \
                 Run with BL415_UPDATE_GOLDEN=1 to update the reference.",
                name,
                bad,
                total,
                frac * 100.0,
                TOLERANCE,
                MAX_BAD_FRACTION * 100.0
            );
        }
        None => {
            save_golden(name, frame);
            panic!(
                "{}: no golden reference found — created one at {:?}. \
                 Review it, then re-run without BL415_UPDATE_GOLDEN to verify.",
                name,
                golden_dir().join(format!("{}.png", name))
            );
        }
    }
}

/// Create a WindowState with the given geometry and maximize/fullscreen flags.
fn make_window(
    id: WindowId,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    maximized: bool,
    fullscreen: bool,
) -> WindowState {
    // BL415: ssd_radius must be non-zero for rounded corners to render.
    // The compositor's window_radius() returns 0 when maximized or fullscreen,
    // but we set the base radius here so the token-driven value is present.
    let ssd_radius = if maximized || fullscreen { 0 } else { 14 };
    WindowState {
        id,
        title: format!("BL415-test-{}", id.0),
        geometry: Rect {
            x,
            y,
            width: w,
            height: h,
        },
        focused: true,
        minimized: false,
        shadow_offset: (0, 0),
        ssd_radius,
        maximized,
        fullscreen,
        always_on_top: false,
        chrome: true,
        app_id: "bl415-test".to_string(),
        saved_geometry: None,
        next_configure_serial: 0,
        pending_configure: None,
        demands_attention: false,
        popups: Vec::new(),
        hovered_button: None,
        titlebar_pointer: false,
        hover_t: None,
        press_t: None,
        press_ms: 0,
        press_on: false,
        app_opacity: 1.0,
        hover_ms: 0,
        hover_on: false,
        hover_from: None,
        tabs: Vec::new(),
        toolbar: Vec::new(),
        focus_t: None,
        pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
        drag_pointer_origin: None,
        drag_window_origin: None,
        snap_preview: None,
        unified_title: None, unified_row: None,
        titlebar: Default::default(),
        tiled: false,
        drag_start_output: None,
        bound: true,
        store: false,
        icon_verified: false,
        desktop_plane: false,
        tab_group: None,
        tab_index: 0,
        sheet_parent: None,
        output_id: None,
        sheet_anchor: None,
        host_id: None,
        client_pixels: None,
        client_dmabuf: None,
        client_seq: 1,
        client_prev: 0,
        client_rows: None,
        client_released: false,
        client_dest: None,
        client_opaque: false,
        protection: or10::Protection::default(),
        focus_ms: 0,
        focus_from: None,
        placeholder_created_at: None,
        orphan_since: None,
        map_anim_start: None,
        map_anim_ms: 0,
        close_anim_start: None,
        close_anim_ms: 0,
        rule_opacity: 1.0,
    }
}

// ─── BL415: normal window has shadows and rounded corners ─────────

/// A normal floating window must render with rounded corners (ssd_radius=14)
/// and a drop shadow from design tokens. The golden image captures the
/// complete composited frame including shadow bleed outside the window bounds.
#[test]
fn bl415_normal_window_has_shadow_and_rounded_corners() {
    let mut st = CompositorState::new(out());
    let wid = WindowId(1);
    // Centre a 600x400 window on the 1920x1080 output, below the 28px bar.
    let ws = make_window(wid, 660, 200, 600, 400, false, false);
    st.windows.insert(wid, ws);

    let frame = shell::capture_screenshot(&st).expect("capture_screenshot must succeed");
    assert_eq!(frame.len(), (W as usize) * (H as usize) * 4);
    assert_golden("bl415_normal_window_shadow_corners", &frame);
}

// ─── BL415: maximized window has NO shadow or rounded corners ─────

/// A maximized window must render edge-to-edge with no shadow and no
/// rounded corners. window_radius() returns 0 when maximized, which
/// zeroes the border width and disables corner cutting.
#[test]
fn bl415_maximized_window_no_shadow_no_corners() {
    let mut st = CompositorState::new(out());
    let wid = WindowId(2);
    // Maximized window fills the work area (below 28px bar).
    let ws = make_window(wid, 0, 28, W, H - 28, true, false);
    st.windows.insert(wid, ws);

    let frame = shell::capture_screenshot(&st).expect("capture_screenshot must succeed");
    assert_eq!(frame.len(), (W as usize) * (H as usize) * 4);
    assert_golden("bl415_maximized_no_shadow_no_corners", &frame);
}

// ─── BL415: fullscreen window has NO shadow or rounded corners ────

/// A fullscreen window must render edge-to-edge covering the entire output
/// including the bar area, with no shadow and no rounded corners.
#[test]
fn bl415_fullscreen_window_no_shadow_no_corners() {
    let mut st = CompositorState::new(out());
    let wid = WindowId(3);
    let ws = make_window(wid, 0, 0, W, H, false, true);
    st.windows.insert(wid, ws);

    let frame = shell::capture_screenshot(&st).expect("capture_screenshot must succeed");
    assert_eq!(frame.len(), (W as usize) * (H as usize) * 4);
    assert_golden("bl415_fullscreen_no_shadow_no_corners", &frame);
}
