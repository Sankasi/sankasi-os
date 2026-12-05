//! BL595: XWayland SSD focus ring and button dimming — X11 windows must receive
//! the same server-side title bar focus ring and active/inactive button dimming
//! as native Wayland windows.
//!
//! This headless render test creates two windows (one focused, one unfocused)
//! via the XWayland registration path, renders their SSD decorations, and
//! verifies:
//! 1. The focused X11 window's traffic-light buttons use active colours.
//! 2. The unfocused X11 window's traffic-light buttons use inactive (muted) colours.
//! 3. The focused window's border/ring pixels differ from the unfocused window's.
//! 4. Active button brightness exceeds inactive by ≥20% (per spec §3.1).
//!
//! Evidence gap: check-wn1-titlebar.sh and check-wn1-hover.sh cover native
//! windows only; this test closes the XWayland coverage gap.

use sankasi_compositor::shell::{self, SsdLook};
use sankasi_compositor::ssd;
use sankasi_compositor::output::Transform;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect};
use sankasi_compositor::windows;
use sankasi_compositor::xwayland::{XWaylandManager, XwmEvent};

const TOP_BAR_HEIGHT: u32 = 32;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL595-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: Transform::Normal,
    })
}

/// Sample a single pixel from an RGBA buffer at (x, y).
fn sample_pixel(pixels: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let idx = ((y * w + x) * 4) as usize;
    if idx + 2 < pixels.len() {
        [pixels[idx], pixels[idx + 1], pixels[idx + 2]]
    } else {
        [0, 0, 0]
    }
}

/// Perceived luminance of an RGB colour (ITU-R BT.709).
fn luminance(rgb: [u8; 3]) -> f64 {
    0.2126 * rgb[0] as f64 + 0.7152 * rgb[1] as f64 + 0.0722 * rgb[2] as f64
}

/// Render the SSD title bar for a given window state into a pixel buffer.
/// Returns (pixels, width, height, origin_x, origin_y).
fn render_titlebar(
    ws: &sankasi_compositor::state::WindowState,
    look: &SsdLook,
) -> (Vec<u8>, u32, u32, i32, i32) {
    let tb = ssd::titlebar_rect(ws);
    let frame_w = tb.width + 20;
    let frame_h = tb.height + 20;
    let origin_x = tb.x - 10;
    let origin_y = tb.y - 10;
    let mut pixels = vec![0u8; (frame_w as usize) * (frame_h as usize) * 4];

    shell::draw_ssd_at(
        &mut pixels,
        frame_w,
        frame_h,
        ws,
        1, // scale
        (origin_x, origin_y),
        look,
    );

    (pixels, frame_w, frame_h, origin_x, origin_y)
}

/// BL595 acceptance: focused X11 window buttons use active colours,
/// unfocused X11 window buttons use inactive (muted) colours, and
/// active buttons are measurably brighter than inactive ones.
#[test]
fn bl595_xwayland_focused_vs_unfocused_button_dimming() {
    let mut mgr = XWaylandManager::with_defaults();
    let mut state = headless_state();

    // Spawn XWayland (headless: simulated PID).
    let _display = mgr.spawn_for_client(&state).unwrap();

    // Register two X11 windows via XWM events.
    mgr.handle_xwm_event(
        &mut state,
        XwmEvent::MapWindow {
            window_id: 5001,
            title: "xterm-focused".into(),
            geometry: Rect {
                x: 50,
                y: 50 + TOP_BAR_HEIGHT as i32,
                width: 800,
                height: 600,
            },
        },
    );
    mgr.handle_xwm_event(
        &mut state,
        XwmEvent::MapWindow {
            window_id: 5002,
            title: "xterm-unfocused".into(),
            geometry: Rect {
                x: 900,
                y: 50 + TOP_BAR_HEIGHT as i32,
                width: 800,
                height: 600,
            },
        },
    );

    // Focus the first X11 window using windows::set_focus which properly
    // syncs ws.focused on all windows (unlike focus_x11_window which only
    // sets state.focused_window).
    let focused_wid = mgr
        .compositor_window_id(5001)
        .expect("focused xterm must be tracked");
    let unfocused_wid = mgr
        .compositor_window_id(5002)
        .expect("unfocused xterm must be tracked");
    windows::set_focus(&mut state, Some(focused_wid));

    // Verify both windows have chrome enabled (SSD).
    let focused_ws = state.windows.get(&focused_wid).unwrap();
    let unfocused_ws = state.windows.get(&unfocused_wid).unwrap();
    assert!(focused_ws.chrome, "focused X11 window must have chrome");
    assert!(unfocused_ws.chrome, "unfocused X11 window must have chrome");
    assert!(focused_ws.focused, "first X11 window must be focused");
    assert!(!unfocused_ws.focused, "second X11 window must NOT be focused");

    let look = SsdLook::for_state(&state);

    // Render both title bars.
    let (focused_px, fw, _fh, fox, foy) = render_titlebar(focused_ws, &look);
    let (unfocused_px, uw, _uh, uox, uoy) = render_titlebar(unfocused_ws, &look);

    // Get button rects for both windows.
    let focused_btns = ssd::button_rects(focused_ws);
    let unfocused_btns = ssd::button_rects(unfocused_ws);

    let centre_offset = 10u32;

    // For each button (minimise, maximise, close), verify:
    // 1. Focused button colour matches active theme token.
    // 2. Unfocused button colour matches inactive theme token.
    // 3. Focused button is brighter than unfocused by ≥20%.
    for (i, name) in ["minimise", "maximise", "close"].iter().enumerate() {
        // Focused button centre pixel.
        let fbx = focused_btns[i].x as u32 - fox as u32 + centre_offset;
        let fby = focused_btns[i].y as u32 - foy as u32 + centre_offset;
        let focused_colour = sample_pixel(&focused_px, fw, fbx, fby);

        // Unfocused button centre pixel.
        let ubx = unfocused_btns[i].x as u32 - uox as u32 + centre_offset;
        let uby = unfocused_btns[i].y as u32 - uoy as u32 + centre_offset;
        let unfocused_colour = sample_pixel(&unfocused_px, uw, ubx, uby);

        // Active button must match the theme's active ctl colour (tolerance 30).
        let expected_active = look.ctl[i];
        let active_match = (focused_colour[0] as i32 - expected_active[0] as i32).abs() <= 30
            && (focused_colour[1] as i32 - expected_active[1] as i32).abs() <= 30
            && (focused_colour[2] as i32 - expected_active[2] as i32).abs() <= 30;
        assert!(
            active_match,
            "BL595: focused X11 {} button {:?} must match active theme {:?} (got {:?})",
            name, expected_active, expected_active, focused_colour
        );

        // Inactive button: the theme's inactive ctl colour as drawn, at 60 % opacity over the inactive title bar
        // (docs/design/gap-list.md item 21; BL624 paint code), tolerance 30.
        let expected_inactive: [u8; 3] = [0, 1, 2].map(|c| {
            (look.ctl_inactive[i][c] as f32 * 0.6 + look.bar_inactive_top[c] as f32 * 0.4).round() as u8
        });
        let inactive_match = (unfocused_colour[0] as i32 - expected_inactive[0] as i32).abs() <= 30
            && (unfocused_colour[1] as i32 - expected_inactive[1] as i32).abs() <= 30
            && (unfocused_colour[2] as i32 - expected_inactive[2] as i32).abs() <= 30;
        assert!(
            inactive_match,
            "BL595: unfocused X11 {} button must match inactive theme {:?} (got {:?})",
            name, expected_inactive, unfocused_colour
        );

        // Active button must be measurably brighter than inactive (≥20% luminance ratio).
        let focused_lum = luminance(focused_colour);
        let unfocused_lum = luminance(unfocused_colour);
        let ratio = if unfocused_lum > 0.0 {
            focused_lum / unfocused_lum
        } else {
            f64::MAX
        };
        assert!(
            ratio >= 1.2,
            "BL595: focused X11 {} button luminance ({:.1}) must be ≥1.2× unfocused ({:.1}), got {:.2}×",
            name,
            focused_lum,
            unfocused_lum,
            ratio
        );
    }
}

/// BL595 acceptance: focused X11 window has visible focus ring/border pixels
/// that differ from the unfocused window's border pixels.
#[test]
fn bl595_xwayland_focus_ring_differs_between_focused_and_unfocused() {
    let mut mgr = XWaylandManager::with_defaults();
    let mut state = headless_state();

    let _display = mgr.spawn_for_client(&state).unwrap();

    // Register a single X11 window.
    mgr.handle_xwm_event(
        &mut state,
        XwmEvent::MapWindow {
            window_id: 6001,
            title: "xterm-ring-test".into(),
            geometry: Rect {
                x: 100,
                y: 100 + TOP_BAR_HEIGHT as i32,
                width: 600,
                height: 400,
            },
        },
    );

    let wid = mgr
        .compositor_window_id(6001)
        .expect("xterm must be tracked");

    // Render focused state using windows::set_focus for proper ws.focused sync.
    windows::set_focus(&mut state, Some(wid));
    let look = SsdLook::for_state(&state);
    let ws_focused = state.windows.get(&wid).unwrap().clone();

    // Render the full window decoration (edge + title bar) into a buffer.
    let win_w = ws_focused.geometry.width + 40;
    let win_h = ws_focused.geometry.height + 40;
    let ox = ws_focused.geometry.x - 20;
    let oy = ws_focused.geometry.y - 20;
    let mut focused_deco = vec![0u8; (win_w as usize) * (win_h as usize) * 4];
    shell::draw_window_edge(&mut focused_deco, win_w, win_h, &ws_focused, 1, (ox, oy), &look);
    shell::draw_ssd_at(&mut focused_deco, win_w, win_h, &ws_focused, 1, (ox, oy), &look);

    // Render unfocused state.
    windows::set_focus(&mut state, None);
    let ws_unfocused = state.windows.get(&wid).unwrap().clone();
    let mut unfocused_deco = vec![0u8; (win_w as usize) * (win_h as usize) * 4];
    shell::draw_window_edge(
        &mut unfocused_deco,
        win_w,
        win_h,
        &ws_unfocused,
        1,
        (ox, oy),
        &look,
    );
    shell::draw_ssd_at(
        &mut unfocused_deco,
        win_w,
        win_h,
        &ws_unfocused,
        1,
        (ox, oy),
        &look,
    );

    // Sample border pixels along the left edge of the window where the
    // ring/border should be visible. The window content starts at bound.x,
    // so the border is just outside it. Sample at multiple points to find
    // a non-zero difference.
    let mut max_diff = 0i32;
    let border_x = (ws_focused.geometry.x - ox) as u32;
    for dy in 0..win_h.min(100) {
        let focused_border = sample_pixel(&focused_deco, win_w, border_x, dy);
        let unfocused_border = sample_pixel(&unfocused_deco, win_w, border_x, dy);
        let diff = (focused_border[0] as i32 - unfocused_border[0] as i32).abs()
            + (focused_border[1] as i32 - unfocused_border[1] as i32).abs()
            + (focused_border[2] as i32 - unfocused_border[2] as i32).abs();
        max_diff = max_diff.max(diff);
    }

    assert!(
        max_diff > 10,
        "BL595: X11 window focus ring/border must differ between focused and unfocused states (max_diff={})",
        max_diff
    );
}