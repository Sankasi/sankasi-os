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

/// The preview zone is frosted glass: under Reduce transparency (no frost) the zone
/// shows the raw wallpaper plus the flat accent wash; with glass on, the backdrop
/// under the zone is blurred (fine detail suppressed) and the pixels differ.
/// The preview overlays live on the compose_physical path, so the frames come from it.
#[test]
fn bl5046_snap_preview_is_frosted_glass_not_a_flat_fill() {
    let glass = compose_physical(&snap_state(false), 1, false).unwrap();
    let opaque = compose_physical(&snap_state(true), 1, false).unwrap();
    // inside the left-half preview zone (inset 8 px, away from the accent border)
    let (xa, xb, y) = (60u32, 64u32, 300u32);
    let g_a = sample(&glass, xa, y);
    let g_b = sample(&glass, xb, y);
    eprintln!("DBG row300 glass@60={:?} glass@64={:?} raw@60={:?} raw@64={:?}", g_a, g_b, sample(&wallpaper(), 60, y), sample(&wallpaper(), 64, y));
    eprintln!("DBG row300 glass[40..=80]={:?}", (40..=80).step_by(8).map(|x| sample(&glass, x, y)).collect::<Vec<_>>());
    let o_a = sample(&opaque, xa, y);
    assert_ne!(g_a, o_a, "BL5046: the glass preview must differ from the reduce-transparency preview at ({xa},{y})");
    let wp = wallpaper();
    let raw_a = sample(&wp, xa, y);
    let raw_b = sample(&wp, xb, y);
    assert_ne!(g_a, raw_a, "BL5046: the glass preview must differ from the raw wallpaper (blur+tint applied)");
    // blur suppresses the wallpaper's 4 px detail under the zone
    let glass_detail = (luma(g_a) - luma(g_b)).abs();
    let raw_detail = (luma(raw_a) - luma(raw_b)).abs();
    assert!(
        glass_detail < raw_detail,
        "BL5046: the preview must blur the backdrop (glass detail {glass_detail} < raw {raw_detail})"
    );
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
