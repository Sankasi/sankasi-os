//! BL1311: real maximize/restore configures and rendered geometry, not flags alone.
use crate::{
    shell, ssd,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    windows, xdg_shell,
};
const ID: WindowId = WindowId(1311);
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
        "Maximize pixels".into(),
        Rect {
            x: 0,
            y: 112,
            width: 640,
            height: 160,
        },
        format!("bl1311.fixture.{}", ssd::buttons_left()),
    );
    let ws = s.windows.get_mut(&ID).unwrap();
    // Prime a floating decoration with the *same width* as the maximized one.
    // A missing state bit in the cache key must not hide behind a width change.
    ws.geometry = Rect {
        x: 0,
        y: 112,
        width: 640,
        height: 160,
    };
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
        assert!(
            points.len() > 10,
            "traffic light must actually render, colour={c:?}, scale={scale}"
        );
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
        &mut after,
        w,
        h,
        ws,
        Rect {
            x: 96,
            y: 96,
            width: edge.width,
            height: edge.height,
        }
        .into(),
        &look,
        look.shadow_tint,
        scale,
    );
    before
        .chunks_exact(4)
        .zip(after.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count()
}
fn maximize(s: &mut CompositorState) {
    let serial = xdg_shell::request_maximize(s, ID).unwrap();
    assert!(
        !s.windows[&ID].maximized,
        "request alone cannot change committed state"
    );
    xdg_shell::ack_configure(s, ID, serial).unwrap();
    fill(s);
}

#[test]
#[serial_test::serial]
fn bl1311_maximize_restore_preserves_rendered_traffic_lights_and_square_top_corners() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback); bl1311_maximize_restore_preserves_rendered_traffic_lights_and_square_top_corners_with_the_acrylic is the shipped default
    crate::window_acrylic::set_enabled_for_test(false);
    bl1311_maximize_restore_preserves_rendered_traffic_lights_and_square_top_corners_body(false);
}

/// BL4415: with the window acrylic on: the corners are square glass without a rim (each corner pixel is the material of the same row 3 px in,
/// within the grain), the traffic lights stay put and the maximized window casts no shadow.
#[test]
#[serial_test::serial]
fn bl1311_maximize_restore_preserves_rendered_traffic_lights_and_square_top_corners_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1311_maximize_restore_preserves_rendered_traffic_lights_and_square_top_corners_body(true);
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl1311_maximize_restore_preserves_rendered_traffic_lights_and_square_top_corners_body(acrylic: bool) {
    struct Side(bool);
    impl Drop for Side {
        fn drop(&mut self) {
            ssd::set_buttons_left(self.0);
        }
    }
    let _side = Side(ssd::buttons_left());
    for left in [true, false] {
        ssd::set_buttons_left(left);
        for dark in [true, false] {
            for unified in [false, true] {
                for scale in [1.0_f64, 1.25, 1.5, 2.0] {
                    let mut s = scene(dark, unified, scale);
                    let original = s.windows[&ID].geometry;
                    let floating = shell::capture_screenshot(&s).unwrap();
                    let bounds = discs(&floating, &s, scale);
                    let close_centre = (bounds[0].0 + bounds[0].2) as f64 / 2.0;
                    assert_eq!(
                        close_centre < 320.0 * scale,
                        left,
                        "fixture must use the requested control layout"
                    );
                    assert!(
                        shadow_pixels(&s, scale.ceil() as u32) > 100,
                        "floating shadow is a positive control"
                    );
                    maximize(&mut s);
                    assert_eq!(
                        s.windows[&ID].geometry.width, original.width,
                        "exercise same-width cache transition"
                    );
                    let maximized = shell::capture_screenshot(&s).unwrap();
                    let actual = discs(&maximized, &s, scale);
                    // BL5028: the BL4916 glass title bar blurs its backdrop, so a disc's
                    // anti-aliased edge rows blend with a background that differs between
                    // floating and maximized; the first exactly-identity-coloured row can
                    // round one pixel apart. One pixel of AA rounding is not movement.
                    let coord = |d: &(i32, i32, i32, i32), j: usize| [d.0, d.1, d.2, d.3][j];
                    for (i, (f, m)) in bounds.iter().zip(actual.iter()).enumerate() {
                        for j in 0..4 {
                            assert!(
                                (coord(f, j) - coord(m, j)).abs() <= 1,
                                "traffic-light pixels moved: disc {i} coord {j} floating {f:?} maximized {m:?} left={left} dark={dark} unified={unified} scale={scale}"
                            );
                        }
                    }
                    let tb = ssd::titlebar_rect(&s.windows[&ID]);
                    let (w, _) = s.output.physical_size;
                    let top = (tb.y as f64 * scale).round() as u32;
                    let l = (tb.x as f64 * scale).round() as u32;
                    let r = ((tb.x as f64 + tb.width as f64) * scale).round() as u32;
                    for y in top..top + (2.0 * scale) as u32 {
                        let body = pixel(&maximized, w, (l + r) / 2, y);
                        if unified {
                            // BL1523: at a fractional scale the client buffer is resampled with a Lanczos filter, whose lobes overshoot a
                            // few levels on the rows beside a sharp edge (the window top against the desktop); an integer scale is exact
                            let tol: i32 = if (scale - scale.round()).abs() > 1e-9 { 4 } else { 0 };
                            assert!(
                                body.iter().zip(CLIENT).all(|(a, b)| (*a as i32 - b as i32).abs() <= tol),
                                "real unified client pixels: left={left} dark={dark} scale={scale} y={y} (titlebar top {top}): {body:?} vs {CLIENT:?}"
                            );
                        }
                        for x in (l..l + (2.0 * scale) as u32).chain(r - (2.0 * scale) as u32..r) {
                            if acrylic && !unified {
                                let inner = if x < (l + r) / 2 { x + (3.0 * scale) as u32 } else { x - (3.0 * scale) as u32 };
                                let (p, q) = (pixel(&maximized, w, x, y), pixel(&maximized, w, inner, y));
                                assert!((0..3).all(|c| p[c].abs_diff(q[c]) <= 4), "top corner is not square glass: left={left} dark={dark} scale={scale}, x={x}, y={y}: {p:?} vs {q:?}");
                            } else {
                                assert_eq!(pixel(&maximized,w,x,y),body,"top corner is not square: left={left} dark={dark} unified={unified} scale={scale}, x={x}, y={y}");
                            }
                        }
                    }
                    assert_eq!(
                        shadow_pixels(&s, scale.ceil() as u32),
                        0,
                        "maximized shadow must paint nothing"
                    );
                    if let Ok(dir) = std::env::var("BL1311_RENDER_DIR") {
                        if left && scale == 1.0 {
                            std::fs::create_dir_all(&dir).unwrap();
                            let name = format!(
                                "{}-{}",
                                if dark { "dark" } else { "light" },
                                if unified { "unified" } else { "ssd" }
                            );
                            image::save_buffer(
                                format!("{dir}/{name}-maximized.png"),
                                &maximized,
                                w,
                                s.output.physical_size.1,
                                image::ColorType::Rgba8,
                            )
                            .unwrap();
                            image::save_buffer(
                                format!("{dir}/{name}-floating.png"),
                                &floating,
                                w,
                                s.output.physical_size.1,
                                image::ColorType::Rgba8,
                            )
                            .unwrap();
                        }
                    }
                    let serial = xdg_shell::request_unmaximize(&mut s, ID).unwrap();
                    xdg_shell::ack_configure(&mut s, ID, serial).unwrap();
                    fill(&mut s);
                    assert_eq!(s.windows[&ID].geometry, original);
                    let restored = shell::capture_screenshot(&s).unwrap();
                    assert_eq!(discs(&restored, &s, scale), bounds);
                    // The independent top-bar band is outside this window's
                    // contract. Exclude it to avoid clock-rollover noise if a
                    // live bar is present; retain every window/shadow pixel.
                    let first = (top * s.output.physical_size.0 * 4) as usize;
                    assert_eq!(
                        &restored[first..],
                        &floating[first..],
                        "restore must recover the complete original window and shadow"
                    );
                }
            }
        }
    }
}

#[test]
fn bl1311_gpu_factors_remove_shadow_extent_and_fill_both_maximized_top_corners() {
    for dark in [true, false] {
        for scale in [1_u32, 2] {
            let mut s = scene(dark, false, scale as f64);
            let look = shell::SsdLook::for_state(&s);
            let floating = crate::gpu::layers::window_deco(&s.windows[&ID], scale, &look).unwrap();
            let edge = ssd::edge_rect(&s.windows[&ID]);
            assert!(
                floating.size.0 > edge.width * scale || floating.size.1 > edge.height * scale,
                "floating GPU factors include shadow"
            );
            maximize(&mut s);
            for focused in [true, false] {
                let ws = s.windows.get_mut(&ID).unwrap();
                ws.focused = focused;
                ws.focus_t = Some(std::time::Instant::now());
                ws.focus_from = Some(0.5);
                ws.focus_ms = 140;
                let deco = crate::gpu::layers::window_deco(ws, scale, &look).unwrap();
                let edge = ssd::edge_rect(ws);
                assert_eq!(deco.at, (edge.x * scale as i32, edge.y * scale as i32));
                assert_eq!(
                    deco.size,
                    (edge.width * scale, edge.height * scale),
                    "no GPU shadow margin, even during focus fades"
                );
                let tb = ssd::titlebar_rect(ws);
                let top = (tb.y - edge.y) as u32 * scale;
                for y in top..top + 2 * scale {
                    for x in (0..2 * scale).chain(deco.size.0 - 2 * scale..deco.size.0) {
                        let at = ((y * deco.size.0 + x) * 4) as usize;
                        assert_eq!(
                            &deco.k[at..at + 3],
                            &[0, 0, 0],
                            "GPU top corner must completely replace its backdrop"
                        );
                        assert!(
                            deco.p[at..at + 3].iter().any(|&v| v > 0),
                            "GPU corner must contain real title-bar ink"
                        );
                    }
                }
                assert_eq!(
                    shadow_pixels(&s, scale),
                    0,
                    "focus fade cannot resurrect maximized elevation"
                );
            }
        }
    }
}

