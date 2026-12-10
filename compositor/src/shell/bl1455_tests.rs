//! BL1455: Maximized window rendering conformance — headless render verification.
//!
//! Three contract points verified by real pixel measurement:
//! 1. Top two corner radii become 0 (square corners) when maximized
//! 2. Traffic light buttons stay in their correct positions after maximize
//! 3. Window shadow is completely removed when maximized
//!
//! Uses the same test infrastructure as BL1311 (scene, maximize, shadow_pixels,
//! discs helpers) to render real compositor output and measure pixels directly.

use crate::{
    shell, ssd,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    windows, xdg_shell,
};

const ID: WindowId = WindowId(1455);
const CLIENT: [u8; 4] = [37, 61, 83, 255];
const COLOURS: [[u8; 3]; 3] = [[232, 100, 90], [232, 180, 74], [90, 186, 168]];

fn scene(dark: bool, unified: bool, scale: f64) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: ((640.0 * scale) as u32, (420.0 * scale) as u32),
        scale,
        ..Default::default()
    });
    s.windows_dark = dark;
    s.active_theme.colours.glass_opacity = 1.0;
    s.display_modes.reduced_motion = true;
    s.cursor_position = (620.0, 410.0);
    windows::add_window(
        &mut s,
        ID,
        "BL1455 fixture".into(),
        Rect { x: 0, y: 112, width: 640, height: 160 },
        format!("bl1455.fixture.{}", ssd::buttons_left()),
    );
    let ws = s.windows.get_mut(&ID).unwrap();
    ws.geometry = Rect { x: 0, y: 112, width: 640, height: 160 };
    ws.chrome = !unified;
    ws.unified_title = unified.then_some(80);
    ws.maximized = false;
    ws.focused = true;
    ws.focus_t = None;
    ws.focus_from = None;
    ws.map_anim_start = None;
    ws.titlebar_pointer = false;
    ws.hovered_button = None;
    ws.pressed_button = None;
    s.motion.active.clear();
    s.motion.ghosts.clear();
    fill(&mut s);
    s
}

fn fill(s: &mut CompositorState) {
    let ws = s.windows.get_mut(&ID).unwrap();
    ws.client_pixels = Some(ClientBufferPixels {
        width: ws.geometry.width,
        height: ws.geometry.height,
        scale: 1,
        pixels: CLIENT.repeat((ws.geometry.width * ws.geometry.height) as usize),
    });
}

fn pixel(frame: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    frame[i..i + 4].try_into().unwrap()
}

fn discs(frame: &[u8], s: &CompositorState, scale: f64) -> [(i32, i32, i32, i32); 3] {
    let tb = ssd::titlebar_rect(&s.windows[&ID]);
    let (w, _) = s.output.physical_size;
    let ox = (tb.x as f64 * scale).round() as u32;
    let oy = (tb.y as f64 * scale).round() as u32;
    COLOURS.map(|c| {
        let mut points = Vec::new();
        for y in oy..oy + (28.0 * scale) as u32 {
            for x in ox..ox + (tb.width as f64 * scale) as u32 {
                if pixel(frame, w, x, y) == [c[0], c[1], c[2], 255] {
                    points.push((x as i32 - ox as i32, y as i32 - oy as i32));
                }
            }
        }
        assert!(points.len() > 10, "traffic light must render, colour={c:?}, scale={scale}");
        (
            points.iter().map(|p| p.0).min().unwrap(),
            points.iter().map(|p| p.1).min().unwrap(),
            points.iter().map(|p| p.0).max().unwrap(),
            points.iter().map(|p| p.1).max().unwrap(),
        )
    })
}

fn shadow_pixels(s: &CompositorState, scale: u32) -> usize {
    let ws = &s.windows[&ID];
    let edge = ssd::edge_rect(ws);
    let (w, h) = ((edge.width + 192) * scale, (edge.height + 192) * scale);
    let before = [211, 219, 227, 255].repeat((w * h) as usize);
    let mut after = before.clone();
    let look = shell::SsdLook::for_state(s);
    windows::motion::draw_window_shadow(
        &mut after, w, h, ws,
        Rect { x: 96, y: 96, width: edge.width, height: edge.height }.into(),
        &look, look.shadow_tint, scale,
    );
    before.chunks_exact(4).zip(after.chunks_exact(4))
        .filter(|(a, b)| a != b).count()
}

fn maximize(s: &mut CompositorState) {
    let serial = xdg_shell::request_maximize(s, ID).unwrap();
    xdg_shell::ack_configure(s, ID, serial).unwrap();
    fill(s);
}

/// BL1455: maximized window top two corners are square (radius 0).
/// Verifies that pixels at the top-left and top-right corners of the
/// titlebar match the body colour, not a rounded-corner background.
#[test]
fn bl1455_maximized_top_corners_are_square() {
    // BL4415: the rollback chrome (SANKASI_WINDOW_ACRYLIC=0); the acrylic's version is bl4415_maximized_top_corners_are_square_glass_without_a_rim
    crate::window_acrylic::set_enabled_for_test(false);
    for dark in [true, false] {
        for unified in [false, true] {
            for scale in [1.0_f64, 2.0] {
                let mut s = scene(dark, unified, scale);
                maximize(&mut s);
                let frame = shell::capture_screenshot(&s).unwrap();
                let tb = ssd::titlebar_rect(&s.windows[&ID]);
                let (w, _) = s.output.physical_size;
                let top = (tb.y as f64 * scale).round() as u32;
                let l = (tb.x as f64 * scale).round() as u32;
                let r = ((tb.x as f64 + tb.width as f64) * scale).round() as u32;
                // Sample 2×scale pixels at each top corner — all must be body colour
                for y in top..top + (2.0 * scale) as u32 {
                    let body = pixel(&frame, w, (l + r) / 2, y);
                    for x in (l..l + (2.0 * scale) as u32)
                        .chain(r - (2.0 * scale) as u32..r)
                    {
                        assert_eq!(
                            pixel(&frame, w, x, y), body,
                            "BL1455: top corner must be square: dark={dark} unified={unified} scale={scale} x={x} y={y}"
                        );
                    }
                }
            }
        }
    }
}

/// BL1455: traffic light buttons stay in their correct positions after maximize.
/// The three macOS-style control discs must render at identical relative offsets
/// within the titlebar whether the window is floating or maximized.
#[test]
#[serial_test::serial]
fn bl1455_traffic_lights_stay_in_place_when_maximized() {
    for dark in [true, false] {
        for unified in [false, true] {
            for scale in [1.0_f64, 2.0] {
                let mut s = scene(dark, unified, scale);
                let floating_frame = shell::capture_screenshot(&s).unwrap();
                let floating_bounds = discs(&floating_frame, &s, scale);
                maximize(&mut s);
                let max_frame = shell::capture_screenshot(&s).unwrap();
                let max_bounds = discs(&max_frame, &s, scale);
                // BL5028: the BL4916 glass title bar blurs its backdrop, so a disc's
                // anti-aliased edge rows blend with a background that differs between
                // floating and maximized; the first exactly-identity-coloured row can
                // round one pixel apart. One pixel of AA rounding is not movement.
                let coord = |d: &(i32, i32, i32, i32), j: usize| [d.0, d.1, d.2, d.3][j];
                for (i, (f, m)) in floating_bounds.iter().zip(max_bounds.iter()).enumerate() {
                    for j in 0..4 {
                        assert!(
                            (coord(f, j) - coord(m, j)).abs() <= 1,
                            "BL1455: traffic lights must not move on maximize: disc {i} coord {j} floating {f:?} maximized {m:?} dark={dark} unified={unified} scale={scale}"
                        );
                    }
                }
            }
        }
    }
}

/// BL1455: maximized window shadow is completely removed.
/// draw_window_shadow must produce zero changed pixels when the window
/// is maximized, since window_radius returns 0 for maximized state.
#[test]
fn bl1455_maximized_shadow_is_removed() {
    for dark in [true, false] {
        for scale in [1_u32, 2] {
            let mut s = scene(dark, false, scale as f64);
            // Positive control: floating window must have shadow
            assert!(
                shadow_pixels(&s, scale) > 100,
                "BL1455: floating window must have shadow (positive control): dark={dark} scale={scale}"
            );
            maximize(&mut s);
            assert_eq!(
                shadow_pixels(&s, scale), 0,
                "BL1455: maximized shadow must paint nothing: dark={dark} scale={scale}"
            );
        }
    }
}

/// BL1455: window_radius returns 0 for maximized windows.
/// This is the root cause that makes corners square and removes shadows.
#[test]
fn bl1455_window_radius_is_zero_when_maximized() {
    let mut s = scene(true, false, 1.0);
    assert!(
        ssd::window_radius(&s.windows[&ID]) > 0,
        "BL1455: floating window must have non-zero radius"
    );
    maximize(&mut s);
    assert_eq!(
        ssd::window_radius(&s.windows[&ID]), 0,
        "BL1455: maximized window radius must be 0"
    );
}
/// BL4415 (window acrylic on, the shipped default; coordinator ruling 5 Dec): a maximized window's top corners are square and it has no rim on
/// its edges: the corner pixels of the title bar are the same acrylic as the pixels 3 px further in (within the grain and cloud of the
/// material, on the same row), never the rim's white or the backdrop of a rounded corner.
#[test]
fn bl4415_maximized_top_corners_are_square_glass_without_a_rim() {
    crate::window_acrylic::set_enabled_for_test(true);
    for dark in [true, false] {
        for unified in [false, true] {
            for scale in [1.0_f64, 2.0] {
                let mut s = scene(dark, unified, scale);
                maximize(&mut s);
                let frame = shell::capture_screenshot(&s).unwrap();
                let tb = ssd::titlebar_rect(&s.windows[&ID]);
                let (w, _) = s.output.physical_size;
                let top = (tb.y as f64 * scale).round() as u32;
                let l = (tb.x as f64 * scale).round() as u32;
                let r = ((tb.x as f64 + tb.width as f64) * scale).round() as u32;
                let near = |a: [u8; 4], b: [u8; 4]| (0..3).all(|c| a[c].abs_diff(b[c]) <= 4);
                for y in top..top + (2.0 * scale) as u32 {
                    for (x, inner) in (l..l + (2.0 * scale) as u32).map(|x| (x, x + 3 * scale as u32)).chain((r - (2.0 * scale) as u32..r).map(|x| (x, x - 3 * scale as u32))) {
                        let (p, q) = (pixel(&frame, w, x, y), pixel(&frame, w, inner, y));
                        assert!(near(p, q), "square, rimless corner: dark={dark} unified={unified} scale={scale} ({x},{y}) {p:?} vs {q:?} further in");
                    }
                }
            }
        }
    }
    crate::window_acrylic::set_enabled_for_test(false);
}
