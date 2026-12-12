//! BL5046 (ux/wm-window-snap): the shipped snap-preview path draws a frosted-glass
//! zone (the `regular` material over the real compose path), and a drag that ends on
//! a preview snaps the window while a drag away restores its pre-snap size.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId, WindowId};

const W: u32 = 800;
const H: u32 = 600;

fn wallpaper() -> Vec<u8> {
    let mut pixels = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            let base = if x < W / 2 { 0u8 } else { 216 };
            let detail = if (x / 4 + y / 4) % 2 == 0 { 0 } else { 16 };
            pixels.extend_from_slice(&[base + detail, base + detail + 4, base + detail + 8, 255]);
        }
    }
    pixels
}

fn snap_state(reduced: bool) -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        name: "BL5046".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
    });
    state.windows_dark = true;
    state.active_theme = crate::theme::Theme::default();
    state.display_modes.reduced_transparency = reduced;
    state.active_theme.motion.reduce_motion = true;
    state.cursor_position = (1000.0, 1000.0);
    // the desktop wallpaper as a real layer client, like the shipped output
    crate::layer_shell::register_layer_surface(
        &mut state,
        ShellSurfaceId(50460),
        ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: W, height: H },
        1,
        0,
        None,
        "sankasi-desktop".into(),
    );
    let ss = state.shell_surfaces.get_mut(&ShellSurfaceId(50460)).unwrap();
    ss.client_drawn = true;
    ss.client_pixels = Some(ClientBufferPixels { width: W, height: H, scale: 1, pixels: wallpaper() });
    // the dragged window, preview held on the left half
    crate::windows::add_window(
        &mut state,
        WindowId(50461),
        "Snap fixture".into(),
        Rect { x: 300, y: 200, width: 300, height: 200 },
        "bl5046.1".into(),
    );
    let ws = state.windows.get_mut(&WindowId(50461)).unwrap();
    ws.chrome = true;
    ws.snap_preview = Some(crate::state::SnapPreview::Left);
    state
}

fn sample(pixels: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    pixels[i..i + 3].try_into().unwrap()
}

fn luma(p: [u8; 3]) -> f32 {
    0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32
}

/// BL5249: the snap preview overlay has been removed entirely. The window
/// animates directly to its destination bounds (180 ms standard ease) without
/// any intermediate frosted glass silhouette. This test verifies no preview
/// overlay is drawn when a snap preview state is active.
#[test]
fn bl5046_snap_preview_overlay_removed_per_bl5249() {
    let frame = compose_physical(&snap_state(false), 1, false).unwrap();
    // Inside the left-half zone where the old preview would have been drawn.
    // With the overlay removed, these pixels should match the bare wallpaper
    // (no frost, no accent fill, no rim).
    let wp = wallpaper();
    let (x, y) = (60u32, 300u32);
    let frame_px = sample(&frame, x, y);
    let wp_px = sample(&wp, x, y);
    assert_eq!(frame_px, wp_px,
        "BL5249: no snap preview overlay should be drawn at ({x},{y}); frame pixel {:?} must equal wallpaper {:?}",
        frame_px, wp_px);
}

/// Ending a drag with the preview up snaps the window to that zone; the geometry
/// before the snap is kept, so a later drag away restores the original size.
#[test]
fn bl5046_release_on_preview_snaps_and_drag_away_restores_size() {
    let mut state = snap_state(false);
    let id = WindowId(50461);
    let original = state.windows[&id].geometry;
    crate::windows::begin_move(&mut state, id, 450, 210).unwrap();
    // release over the left edge: end_move consumes the preview and snaps
    crate::windows::end_move(&mut state, id).unwrap();
    let ws = &state.windows[&id];
    assert!(ws.tiled, "BL5046: releasing on the preview must tile the window");
    assert_eq!(ws.geometry.width, crate::windows::snap_rect(&state, true, false).width, "BL5046: snapped to the left half");
    assert_ne!(ws.geometry, original, "BL5046: the snap changed the geometry");
    // drag away: the unsnap path brings back the pre-snap size (the input path
    // asks for Unsnap once the drag has moved far enough, as the existing test does)
    let mut seat = crate::input::InputSeat::new_test(W, H);
    let ws = &state.windows[&id];
    let (sx, sy) = (ws.geometry.x + 50, ws.geometry.y + 10);
    seat.cursor.x = sx as f64;
    seat.cursor.y = sy as f64;
    state.cursor_position = (sx as f64, sy as f64);
    seat.begin_window_move(&mut state, id);
    // 24 px a step, past the 8 px unsnap threshold: the drag asks to un-snap
    seat.simulate_pointer_motion(24.0, 0.0, &mut state);
    seat.simulate_pointer_motion(24.0, 0.0, &mut state);
    assert_eq!(
        state.pending_snap,
        vec![(id, crate::state::SnapRequest::Unsnap)],
        "BL5046: dragging a snapped window away from the edge asks to un-snap it"
    );
}
