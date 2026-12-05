//! BL1344: measure actual decoration, shadow-pass and composed-frame pixels.
use crate::{
    shell, ssd,
    state::{
        ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId,
        WindowId,
    },
    windows,
};
use sankasi_pane::TileZone;
const A: WindowId = WindowId(13440);
const B: WindowId = WindowId(13441);
const TOP: [u8; 4] = [151, 171, 191, 255];
const LEFT: [u8; 4] = [185, 65, 85, 255];
const RIGHT: [u8; 4] = [45, 115, 195, 255];

fn scene(dark: bool, scale: u32) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (800 * scale, 600 * scale),
        scale: scale as f64,
        ..Default::default()
    });
    s.windows_dark = dark;
    s.active_theme.colours.glass_opacity = 1.0;
    s.display_modes.reduced_motion = true;
    s.cursor_position = (790.0, 590.0);
    shell::add_shell_surface(
        &mut s,
        ShellSurfaceId(1344),
        ShellKind::TopBar,
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 28,
        },
        20,
    );
    let bar = s.shell_surfaces.get_mut(&ShellSurfaceId(1344)).unwrap();
    bar.client_drawn = true;
    bar.client_pixels = Some(ClientBufferPixels {
        width: 800,
        height: 28,
        scale: 1,
        pixels: TOP.repeat(800 * 28),
    });
    add(&mut s, A);
    s
}
fn add(s: &mut CompositorState, id: WindowId) {
    windows::add_window(
        s,
        id,
        "Frame fixture".into(),
        Rect {
            x: 120,
            y: 120,
            width: 400,
            height: 240,
        },
        format!("bl1344.{}", id.0),
    );
    let ws = s.windows.get_mut(&id).unwrap();
    ws.geometry = Rect {
        x: 120,
        y: 120,
        width: 400,
        height: 240,
    };
    ws.chrome = true;
    ws.focused = true;
    ws.maximized = false;
    ws.tiled = false;
    ws.focus_t = None;
    ws.focus_from = None;
    ws.map_anim_start = None;
    s.motion.active.clear();
    s.motion.ghosts.clear();
}
fn fill(s: &mut CompositorState, id: WindowId, colour: [u8; 4]) {
    let ws = s.windows.get_mut(&id).unwrap();
    ws.client_pixels = Some(ClientBufferPixels {
        width: ws.geometry.width,
        height: ws.geometry.height,
        scale: 1,
        pixels: colour.repeat((ws.geometry.width * ws.geometry.height) as usize),
    });
    s.motion.active.clear();
    s.motion.ghosts.clear();
}
fn bar(ws: &crate::state::WindowState, scale: u32, look: &shell::SsdLook) -> Vec<u8> {
    let tb = ssd::titlebar_rect(ws);
    let mut pixels = vec![0; (tb.width * tb.height * scale * scale * 4) as usize];
    shell::draw_ssd_at(
        &mut pixels,
        tb.width * scale,
        tb.height * scale,
        ws,
        scale,
        (tb.x, tb.y),
        look,
    );
    pixels
}
fn px(frame: &[u8], scale: u32, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * (800 * scale) + x) * 4) as usize;
    frame[at..at + 4].try_into().unwrap()
}

// These factor images are consumed by the GPU compositor; no GPU or the test machine is needed
// to measure the actual rasterized decoration textures.
fn gpu_corners(ws: &crate::state::WindowState, scale: u32, look: &shell::SsdLook) {
    let deco = crate::gpu::layers::window_deco(ws, scale, look).unwrap();
    let tb = ssd::titlebar_rect(ws);
    let top = tb.y * scale as i32 - deco.at.1;
    for world_x in [tb.x, tb.x + tb.width as i32 - 1] {
        let x = world_x * scale as i32 - deco.at.0;
        assert!(x >= 0 && top >= 0 && (x as u32) < deco.size.0 && (top as u32) < deco.size.1);
        let at = ((top as u32 * deco.size.0 + x as u32) * 4) as usize;
        assert_eq!(
            &deco.k[at..at + 3],
            &[0, 0, 0],
            "GPU decoration texture must fully cover both square top corners"
        );
        assert!(
            deco.p[at..at + 3].iter().any(|&c| c > 0),
            "opaque title-bar pixels must actually be present"
        );
    }
}

#[test]
fn bl1344_same_width_snap_repaints_square_top_corners_after_a_floating_cache_hit() {
    for dark in [true, false] {
        for scale in [1, 2] {
            let mut s = scene(dark, scale);
            let target = windows::zone_client_rect(&s, true, TileZone::LeftHalf);
            s.windows.get_mut(&A).unwrap().geometry = target;
            let look = shell::SsdLook::for_state(&s);
            let floating = bar(&s.windows[&A], scale, &look);
            assert!(
                floating[3] < 128,
                "positive control: floating top corner is cut away"
            );
            windows::snap_to_tile(&mut s, A, TileZone::LeftHalf).unwrap();
            assert_eq!(
                s.windows[&A].geometry.width, target.width,
                "exercise a same-width cache transition"
            );
            let tiled = bar(&s.windows[&A], scale, &look);
            let w = target.width * scale;
            for y in 0..3 * scale {
                for x in (0..3 * scale).chain(w - 3 * scale..w) {
                    assert_eq!(
                        tiled[((y * w + x) * 4 + 3) as usize],
                        255,
                        "dark={dark} scale={scale}: tiled top corners must be completely painted"
                    );
                }
            }
            gpu_corners(&s.windows[&A], scale, &look);
            let mut cold = s.windows[&A].clone();
            cold.app_id.push_str(".cold");
            assert_eq!(
                tiled,
                bar(&cold, scale, &look),
                "cached tile must match a fresh decoration"
            );
            windows::forget_tiled(&mut s, A);
            assert_eq!(
                bar(&s.windows[&A], scale, &look),
                floating,
                "restoring brings rounded pixels back"
            );
            s.windows.get_mut(&A).unwrap().maximized = true;
            let maximized = bar(&s.windows[&A], scale, &look);
            gpu_corners(&s.windows[&A], scale, &look);
            for y in 0..3 * scale {
                for x in (0..3 * scale).chain(w - 3 * scale..w) {
                    assert_eq!(
                        maximized[((y * w + x) * 4 + 3) as usize],
                        255,
                        "both maximized top corners must be completely painted"
                    );
                }
            }
        }
    }
}

#[test]
fn bl1344_flush_states_remove_real_shadow_pixels_including_focus_fades() {
    for dark in [true, false] {
        for scale in [1, 2] {
            let s = scene(dark, scale);
            let look = shell::SsdLook::for_state(&s);
            for mode in 0..3 {
                for focused in [true, false] {
                    let mut ws = s.windows[&A].clone();
                    ws.maximized = mode == 1;
                    ws.tiled = mode == 2;
                    ws.focused = focused;
                    ws.focus_t = Some(std::time::Instant::now());
                    ws.focus_from = Some(0.5);
                    ws.focus_ms = 140;
                    let frame = ssd::edge_rect(&ws);
                    let edge = Rect {
                        x: 96,
                        y: 96,
                        width: frame.width,
                        height: frame.height,
                    };
                    let (w, h) = ((frame.width + 192) * scale, (frame.height + 192) * scale);
                    let original = [211, 219, 227, 255].repeat((w * h) as usize);
                    let mut pixels = original.clone();
                    windows::motion::draw_window_shadow(
                        &mut pixels,
                        w,
                        h,
                        &ws,
                        edge.into(),
                        &look,
                        look.shadow_tint,
                        scale,
                    );
                    let changed = pixels
                        .chunks_exact(4)
                        .zip(original.chunks_exact(4))
                        .filter(|(a, b)| a != b)
                        .count();
                    if mode == 0 {
                        assert!(
                            changed > 100,
                            "positive control: floating shadow must actually paint"
                        );
                    } else {
                        assert_eq!(changed, 0, "maximized/tiled shadow must paint no pixels, including during a focus fade");
                    }
                }
            }
        }
    }
}

#[test]
fn bl1344_composed_maximize_and_split_frames_keep_the_bar_and_one_pixel_seam() {
    for dark in [true, false] {
        for scale in [1, 2] {
            let mut s = scene(dark, scale);
            s.windows.get_mut(&A).unwrap().minimized = true;
            let background = shell::capture_screenshot(&s).unwrap();
            let target = windows::maximized_rect(&s, true);
            let ws = s.windows.get_mut(&A).unwrap();
            ws.minimized = false;
            ws.maximized = true;
            ws.geometry = target;
            fill(&mut s, A, LEFT);
            let maximized = shell::capture_screenshot(&s).unwrap();
            let first_row = (0..100 * scale)
                .find(|&y| {
                    (100 * scale..700 * scale)
                        .any(|x| px(&maximized, scale, x, y) != px(&background, scale, x, y))
                })
                .unwrap();
            assert_eq!(
                first_row,
                28 * scale,
                "first maximized pixels must begin directly below the rendered top bar"
            );
            for y in 0..28 * scale {
                assert_eq!(
                    px(&maximized, scale, 400 * scale, y),
                    TOP,
                    "top bar stays visible"
                );
            }
            assert_eq!(
                px(&maximized, scale, 400 * scale, 300 * scale),
                LEFT,
                "maximized client really rendered"
            );
            s.windows.get_mut(&A).unwrap().maximized = false;
            add(&mut s, B);
            windows::snap_to_tile(&mut s, A, TileZone::LeftHalf).unwrap();
            windows::snap_to_tile(&mut s, B, TileZone::RightHalf).unwrap();
            fill(&mut s, A, LEFT);
            fill(&mut s, B, RIGHT);
            let split = shell::capture_screenshot(&s).unwrap();
            for x in [200 * scale, 600 * scale] {
                let first_row = (0..100 * scale)
                    .find(|&y| px(&split, scale, x, y) != px(&background, scale, x, y))
                    .unwrap();
                // BL3160: a tiled window keeps the 8 px margin from the top bar
                assert_eq!(
                    first_row,
                    (28 + 8) * scale,
                    "each tiled title bar must start the margin below the rendered top bar"
                );
            }
            let seam_x = (s.windows[&A].geometry.x + s.windows[&A].geometry.width as i32) as u32;
            for y in [150, 300, 500] {
                let row: Vec<_> = ((seam_x - 2) * scale..(seam_x + 3) * scale)
                    .map(|x| px(&split, scale, x, y * scale))
                    .collect();
                assert_eq!(row.iter().filter(|&&p| p != LEFT && p != RIGHT).count(), scale as usize,
                    "the real composed shared edge must contain exactly one logical pixel of divider");
                assert_eq!(row[0], LEFT);
                assert_eq!(*row.last().unwrap(), RIGHT);
            }
            assert_eq!(px(&split, scale, 400 * scale, 10 * scale), TOP);
        }
    }
}
