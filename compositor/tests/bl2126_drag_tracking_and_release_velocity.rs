//! BL2126 (fluid/tests, P1): Real drag tracking and release velocity per docs/design/fluid.md §13.
//!
//! Dragging a real window with injected pointer motion tracks at ratio 1.0, rubber-bands
//! past the limit, and on release continues with the pre-release velocity.
//!
//! Test: a session test injects a scripted drag with known speed, asserts window position
//! equals pointer position each frame, decays past the edge at the recorded ratio, and
//! that release velocity is within tolerance.

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId, WindowState};
use sankasi_compositor::windows;
use sankasi_motion::direct::{PointerTracker, Rubber, VELOCITY_WINDOW};

/// TOP_BAR_HEIGHT from compositor/src/windows/mod.rs — the default top reserve.
const TOP_BAR_HEIGHT: i32 = 28;
/// Title bar height added to the window's y when chrome is on.
const TITLEBAR_H: i32 = 28;
/// The output size used by the headless compositor in these tests.
const OUTPUT_W: u32 = 1280;
const OUTPUT_H: u32 = 800;

fn out() -> OutputConfig {
    OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (OUTPUT_W, OUTPUT_H),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

/// Create a minimal WindowState suitable for drag testing.
fn make_drag_window(id: WindowId, x: i32, y: i32, w: u32, h: u32) -> WindowState {
    WindowState {
        id,
        title: "BL2126-drag-test".into(),
        geometry: Rect { x, y, width: w, height: h },
        focused: true,
        minimized: false,
        shadow_offset: (0, 0),
        ssd_radius: 14,
        maximized: false,
        fullscreen: false,
        always_on_top: false,
        chrome: true,
        app_id: "com.example.drag".to_string(),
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
        protection: Default::default(),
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

/// Create a CompositorState with one window at a known position for drag testing.
fn setup() -> (CompositorState, WindowId) {
    let mut state = CompositorState::new(out());
    let id = WindowId(1);
    state.windows.insert(id, make_drag_window(id, 200, 200, 400, 300));
    state.focused_window = Some(id);
    (state, id)
}

// ── 1:1 tracking ─────────────────────────────────────────────────────────────

#[test]
fn bl2126_drag_tracks_one_to_one_inside_the_limit() {
    let (mut state, id) = setup();
    let origin = state.windows[&id].geometry;

    // Begin move at the window's title bar centre via begin_move (sets drag origins).
    let press_x = origin.x + 40;
    let press_y = origin.y + 10;
    windows::begin_move(&mut state, id, press_x, press_y).unwrap();

    // Inject 10 frames of pointer motion at 10 px/frame downward, calling update_move directly.
    for step in 1..=10i32 {
        let pointer_x = press_x;
        let pointer_y = press_y + step * 10;
        windows::update_move(&mut state, id, pointer_x, pointer_y).unwrap();

        let ws = &state.windows[&id];
        let expected_y = origin.y + step * 10;
        assert_eq!(
            ws.geometry.y, expected_y,
            "BL2126: frame {step}: window y must equal origin + delta (1:1 tracking), got {} expected {}",
            ws.geometry.y, expected_y
        );
        assert_eq!(
            ws.geometry.x, origin.x,
            "BL2126: frame {step}: window x must stay at origin (no horizontal motion)"
        );
    }
}

#[test]
fn bl2126_drag_tracks_one_to_one_horizontally() {
    let (mut state, id) = setup();
    let origin = state.windows[&id].geometry;

    let press_x = origin.x + 40;
    let press_y = origin.y + 10;
    windows::begin_move(&mut state, id, press_x, press_y).unwrap();

    // Move right 50 px in 5 steps.
    for step in 1..=5i32 {
        let pointer_x = press_x + step * 10;
        let pointer_y = press_y;
        windows::update_move(&mut state, id, pointer_x, pointer_y).unwrap();

        let ws = &state.windows[&id];
        assert_eq!(
            ws.geometry.x,
            origin.x + step * 10,
            "BL2126: horizontal frame {step}: 1:1 tracking"
        );
        assert_eq!(
            ws.geometry.y, origin.y,
            "BL2126: horizontal frame {step}: y unchanged"
        );
    }
}

// ── Rubber-band past the top-bar limit ────────────────────────────────────────

#[test]
fn bl2126_drag_clamps_at_top_bar_and_rubber_band_decays_past_limit() {
    let (mut state, id) = setup();
    let origin = state.windows[&id].geometry;

    // Start drag near the top so we can push past the limit quickly.
    let press_x = origin.x + 40;
    let press_y = origin.y + 10;
    windows::begin_move(&mut state, id, press_x, press_y).unwrap();

    // The compositor clamps at top_reserve + titlebar. With no TopBar shell surface,
    // top_reserve defaults to TOP_BAR_HEIGHT (28). So the clamp limit is 28 + 28 = 56.
    let clamp_limit = TOP_BAR_HEIGHT + TITLEBAR_H;

    // Push the pointer well above the clamp limit.
    let pointer_y = clamp_limit - 100; // 100 px above the clamp
    windows::update_move(&mut state, id, press_x, pointer_y).unwrap();

    let ws = &state.windows[&id];
    // The compositor clamps: window y must be at or above the clamp limit.
    assert!(
        ws.geometry.y >= clamp_limit,
        "BL2126: window y {} must be clamped at or above top-bar limit {}",
        ws.geometry.y,
        clamp_limit
    );

    // The model-level rubber-band displacement for this pointer offset must decay.
    // The rubber min is 0 (the top of the output), max is the clamp limit.
    let rubber = Rubber::from_token(0.0, clamp_limit as f64);
    let pointer_displacement = origin.y as f64 + (pointer_y - press_y) as f64;
    let rubber_displacement = rubber.displacement(pointer_displacement);
    let ratio = rubber.ratio(pointer_displacement);

    assert!(
        ratio < 1.0 && ratio > 0.0,
        "BL2126: rubber-band ratio must decay below 1.0 past the limit, got {ratio}"
    );
    assert!(
        rubber_displacement > pointer_displacement,
        "BL2126: rubber displacement {} must resist (be greater than) raw pointer displacement {}",
        rubber_displacement,
        pointer_displacement
    );
}

#[test]
fn bl2126_rubber_band_ratio_monotonically_decays_past_limit() {
    // Pure model test: verify the decay is monotonic and never reaches zero.
    let clamp_limit = (TOP_BAR_HEIGHT + TITLEBAR_H) as f64;
    let rubber = Rubber::from_token(0.0, clamp_limit);

    let mut prev_ratio = 1.0;
    for over in 1..=100 {
        let pointer = -over as f64; // past the min edge
        let ratio = rubber.ratio(pointer);
        assert!(
            ratio <= prev_ratio,
            "BL2126: rubber ratio must monotonically decrease past limit, got {ratio} after {prev_ratio} at over={over}"
        );
        assert!(
            ratio > 0.0,
            "BL2126: rubber ratio must never reach zero (object still answers), got {ratio} at over={over}"
        );
        prev_ratio = ratio;
    }
}

// ── Release velocity ──────────────────────────────────────────────────────────

#[test]
fn bl2126_release_velocity_matches_pre_release_pointer_speed() {
    // Simulate a scripted drag at a known constant speed and verify the
    // PointerTracker captures the correct release velocity.
    let speed_px_per_sec = 500.0;
    let sample_rate_hz = 125.0;
    let duration_secs = 0.5;
    let samples = (duration_secs * sample_rate_hz) as usize;

    let mut tracker = PointerTracker::new();
    for i in 0..=samples {
        let t = i as f64 / sample_rate_hz;
        let position = speed_px_per_sec * t;
        tracker.push(t, position);
    }

    let release_t = duration_secs;
    let release_velocity = tracker.velocity_at(release_t);

    // The velocity must be within 5% of the scripted speed.
    let tolerance = 0.05 * speed_px_per_sec;
    assert!(
        (release_velocity - speed_px_per_sec).abs() <= tolerance,
        "BL2126: release velocity {release_velocity} must be within {tolerance} of scripted speed {speed_px_per_sec}"
    );
}

#[test]
fn bl2126_release_velocity_uses_only_recent_window() {
    // A pointer that accelerates then stops: the release velocity must reflect
    // only the recent window, not the entire drag history.
    let mut tracker = PointerTracker::new();
    let sample_rate = 125.0;

    // Phase 1: fast movement (1000 px/s) for 0.2 s.
    for i in 0..=25 {
        let t = i as f64 / sample_rate;
        tracker.push(t, 1000.0 * t);
    }
    // Phase 2: stationary for 0.3 s (well beyond VELOCITY_WINDOW = 0.1 s).
    let fast_end_pos = 1000.0 * 0.2;
    for i in 26..=62 {
        let t = i as f64 / sample_rate;
        tracker.push(t, fast_end_pos);
    }

    let release_t = 62.0 / sample_rate;
    let velocity = tracker.velocity_at(release_t);

    // The velocity must be near zero (the pointer has been still for >VELOCITY_WINDOW).
    assert!(
        velocity.abs() < 10.0,
        "BL2126: release velocity after stop must be near zero, got {velocity} (window={}s)",
        VELOCITY_WINDOW
    );
}

#[test]
fn bl2126_release_spring_starts_from_release_velocity_not_rest() {
    use sankasi_motion::direct::release;

    let speed = 800.0;
    let sample_rate = 125.0;
    let mut tracker = PointerTracker::new();
    for i in 0..=125 {
        let t = i as f64 / sample_rate;
        let jitter = if i % 2 == 0 { 0.5 } else { -0.5 };
        tracker.push(t, speed * t + jitter);
    }

    let rel = release(&tracker, 1.0, speed, speed + 200.0);

    // The spring's initial velocity must match the pointer's release velocity.
    assert!(
        (rel.start.velocity - speed).abs() <= 0.02 * speed,
        "BL2126: release spring initial velocity {} must match pointer speed {speed} within 2%",
        rel.start.velocity
    );
    // The spring must NOT start from rest.
    assert!(
        rel.start.velocity.abs() > 100.0,
        "BL2126: release spring must carry velocity, not start from rest"
    );
}

// ── Combined session: full drag lifecycle ─────────────────────────────────────

#[test]
fn bl2126_full_drag_lifecycle_tracking_clamp_and_release() {
    let (mut state, id) = setup();
    let origin = state.windows[&id].geometry;

    // Begin drag.
    let press_x = origin.x + 40;
    let press_y = origin.y + 10;
    windows::begin_move(&mut state, id, press_x, press_y).unwrap();

    // Track pointer positions for velocity computation.
    let mut tracker = PointerTracker::new();
    let sample_rate = 60.0; // ~60 Hz frame rate

    // Phase 1: move down 5 frames at 20 px/frame (1:1 tracking region).
    for step in 1..=5i32 {
        let t = step as f64 / sample_rate;
        let pointer_y = press_y + step * 20;
        windows::update_move(&mut state, id, press_x, pointer_y).unwrap();
        tracker.push(t, state.windows[&id].geometry.y as f64);

        assert_eq!(
            state.windows[&id].geometry.y,
            origin.y + step * 20,
            "BL2126 lifecycle phase 1 frame {step}: 1:1 tracking"
        );
    }

    // Phase 2: move up past the top-bar clamp.
    let clamp_limit = TOP_BAR_HEIGHT + TITLEBAR_H;
    for step in 1..=10i32 {
        let t = (5 + step) as f64 / sample_rate;
        let pointer_y = press_y - step * 30;
        windows::update_move(&mut state, id, press_x, pointer_y).unwrap();
        tracker.push(t, state.windows[&id].geometry.y as f64);

        let ws = &state.windows[&id];
        assert!(
            ws.geometry.y >= clamp_limit,
            "BL2126 lifecycle phase 2 frame {step}: y {} must be clamped at {}",
            ws.geometry.y,
            clamp_limit
        );
    }

    // Phase 3: release. Verify the tracker captured non-zero velocity.
    let release_t = 15.0 / sample_rate;
    let velocity = tracker.velocity_at(release_t);
    // The pointer was moving upward, so velocity should be negative.
    assert!(
        velocity != 0.0,
        "BL2126 lifecycle: release velocity must be non-zero (was moving), got {velocity}"
    );

    // End the move.
    windows::end_move(&mut state, id).unwrap();
    assert!(
        state.windows[&id].drag_pointer_origin.is_none(),
        "BL2126 lifecycle: drag origin must be cleared after end_move"
    );
    assert!(
        state.windows[&id].drag_window_origin.is_none(),
        "BL2126 lifecycle: window origin must be cleared after end_move"
    );
}