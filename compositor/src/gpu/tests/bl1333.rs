//! Real EGL readback after pointer transitions, including a warm glyph texture.
use super::bl1345::{picture, Environment};
use super::*;
use crate::{ssd, state::WindowId, windows};
const ID: WindowId = WindowId(1333);
const IDENTITIES: [[u8; 3]; 3] = [[232, 180, 74], [90, 186, 168], [232, 100, 90]];
fn pixel(frame: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    frame[i..i + 3].try_into().unwrap()
}
fn regions(s: &CompositorState, scale: u32) -> [Vec<(u32, u32)>; 3] {
    ssd::button_rects(&s.windows[&ID]).map(|r| {
        let mut points = Vec::new();
        for y in r.y as u32 * scale..(r.y as u32 + r.height) * scale {
            for x in r.x as u32 * scale..(r.x as u32 + r.width) * scale {
                points.push((x, y));
            }
        }
        points
    })
}
fn compare(
    s: &CompositorState,
    g: &mut GpuCompositor,
    scale: u32,
    label: &str,
) -> (Vec<u8>, Vec<u8>, u8) {
    let cpu = picture(s, g, false);
    let gpu = picture(s, g, true);
    let w = s.output.physical_size.0;
    let mut error = 0;
    for roi in regions(s, scale) {
        for (x, y) in roi {
            let a = pixel(&cpu, w, x, y);
            let b = pixel(&gpu, w, x, y);
            for c in 0..3 {
                error = error.max(a[c].abs_diff(b[c]));
            }
        }
    }
    assert!(error<=4,"{label}: GPU traffic-light pixels differ from current CPU state by {error}; stale glyph texture");
    (cpu, gpu, error)
}
fn point(s: &mut CompositorState, x: i32, y: i32) {
    windows::update_hover(s, x, y);
}
fn focus(s: &mut CompositorState, on: bool) {
    windows::set_focus(s, on.then_some(ID));
    for ws in s.windows.values_mut() {
        ws.focus_t = None;
        ws.focus_from = None;
    }
}
fn export(
    s: &CompositorState,
    scale: u32,
    dark: bool,
    unified: bool,
    maximized: bool,
    label: &str,
    frame: &[u8],
) {
    if scale != 2 || unified || maximized {
        return;
    }
    let Ok(dir) = std::env::var("BL1333_RENDER_DIR") else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let tb = ssd::titlebar_rect(&s.windows[&ID]);
    let w = s.output.physical_size.0;
    let mut crop = Vec::new();
    for y in tb.y as u32 * scale..(tb.y as u32 + tb.height) * scale {
        let start = ((y * w + tb.x as u32 * scale) * 4) as usize;
        crop.extend_from_slice(&frame[start..start + (96 * scale * 4) as usize]);
    }
    image::save_buffer(
        std::path::Path::new(&dir).join(format!(
            "{}-{label}-2x.png",
            if dark { "dark" } else { "light" }
        )),
        &crop,
        96 * scale,
        tb.height * scale,
        image::ColorType::Rgba8,
    )
    .unwrap();
}

#[test]
#[serial_test::serial(gpu)]
fn bl1333_real_gpu_hides_cached_traffic_glyphs_after_pointer_leaves_title_bar() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback); bl1333_real_gpu_hides_cached_traffic_glyphs_after_pointer_leaves_title_bar_with_the_acrylic is the shipped default
    crate::window_acrylic::set_enabled_for_test(false);
    bl1333_real_gpu_hides_cached_traffic_glyphs_after_pointer_leaves_title_bar_body();
}

/// BL4415 / BL4429: the same with the window acrylic on (the shipped default): the GPU and the CPU frame agree.
#[test]
#[serial_test::serial(gpu)]
fn bl1333_real_gpu_hides_cached_traffic_glyphs_after_pointer_leaves_title_bar_with_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1333_real_gpu_hides_cached_traffic_glyphs_after_pointer_leaves_title_bar_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl1333_real_gpu_hides_cached_traffic_glyphs_after_pointer_leaves_title_bar_body() {
    let _home = crate::home_guard();
    let _environment = Environment::new();
    struct Side(bool);
    impl Drop for Side {
        fn drop(&mut self) {
            ssd::set_buttons_left(self.0);
        }
    }
    let _side = Side(ssd::buttons_left());
    ssd::set_buttons_left(true);
    let mut measurements = Vec::new();
    for dark in [true, false] {
        for scale in [1_u32, 2] {
            for unified in [false, true] {
                for maximized in [false, true] {
                    let (w, h) = (640 * scale, 480 * scale);
                    let mut s = CompositorState::new(OutputConfig {
                        physical_size: (w, h),
                        scale: scale as f64,
                        ..Default::default()
                    });
                    s.windows_dark = dark;
                    s.display_modes.reduced_transparency = true;
                    s.display_modes.reduced_motion = true;
                    // Keep the cursor overlay out of the measured control pixels. Pointer
                    // presence is driven through the same controller used by backend input.
                    s.cursor_position = (630.0, 470.0);
                    layer(
                        &mut s,
                        1333,
                        ShellKind::DesktopSurface,
                        (0, 0, 640, 480),
                        1,
                        255,
                        0,
                    );
                    s.shell_surfaces
                        .get_mut(&ShellSurfaceId(1333))
                        .unwrap()
                        .client_pixels
                        .as_mut()
                        .unwrap()
                        .pixels = [35, 42, 48, 255].repeat(1280 * 960);
                    s.retained.entering.clear();
                    add_window(&mut s, ID.0, (80, 140), (400, 240), true);
                    let ws = s.windows.get_mut(&ID).unwrap();
                    ws.chrome = !unified;
                    ws.unified_title = unified.then_some(ssd::UNIFIED_INSET);
                    ws.maximized = maximized;
                    ws.hover_t = None;
                    ws.hovered_button = None;
                    ws.titlebar_pointer = false;
                    ws.pressed_button = None;
                    ws.map_anim_start = None;
                    focus(&mut s, true);
                    s.motion.active.clear();
                    s.motion.ghosts.clear();
                    s.motion.seen.insert(ID);
                    let tb = ssd::titlebar_rect(&s.windows[&ID]);
                    let mut g =
                        gpu(w, h).expect("BL1333 requires real headless EGL; no pixel-test skip");
                    // Populate both GPU decoration caches while all three glyphs are shown.
                    point(&mut s, tb.x + 200, tb.y + 14);
                    assert!(
                        s.windows[&ID].titlebar_pointer && s.windows[&ID].hovered_button.is_none()
                    );
                    let (shown_cpu, shown_gpu, _) =
                        compare(&s, &mut g, scale, "focused title-bar entry");
                    export(&s, scale, dark, unified, maximized, "title", &shown_gpu);
                    point(&mut s, tb.x + 200, tb.y + 40);
                    assert!(!s.windows[&ID].titlebar_pointer);
                    let (rest_cpu, rest_gpu, error) =
                        compare(&s, &mut g, scale, "pointer left title bar");
                    export(&s, scale, dark, unified, maximized, "rest", &rest_gpu);
                    let rois = regions(&s, scale);
                    let masks: [Vec<(u32, u32)>; 3] = std::array::from_fn(|i| {
                        rois[i]
                            .iter()
                            .copied()
                            .filter(|&(x, y)| {
                                let a = pixel(&rest_cpu, w, x, y);
                                let b = pixel(&shown_cpu, w, x, y);
                                (0..3).any(|c| b[c].saturating_sub(a[c]) > 10)
                            })
                            .collect()
                    });
                    for (i, mask) in masks.iter().enumerate() {
                        assert!(
                            mask.len() > 3,
                            "control {i} must actually reveal white glyph ink"
                        );
                        for &(x, y) in mask {
                            let rest = pixel(&rest_gpu, w, x, y);
                            let shown = pixel(&shown_gpu, w, x, y);
                            for c in 0..3 {
                                assert!(
                                    rest[c].abs_diff(IDENTITIES[i][c]) <= 2,
                                    "rest must be the solid identity disc, not a glyph"
                                );
                                assert!(
                                    shown[c] >= rest[c].saturating_sub(4),
                                    "glyph ink must move toward white"
                                );
                            }
                        }
                    }
                    measurements.push(serde_json::json!({"dark":dark,"scale":scale,"unified":unified,"maximized":maximized,"stage":"leave_title","max_gpu_cpu_error":error,"glyph_mask_pixels":masks.each_ref().map(|v|v.len())}));
                    // Rest remains glyph-free through another warm frame.
                    let (_, again, _) = compare(&s, &mut g, scale, "rest repaint");
                    for roi in &rois {
                        for &(x, y) in roi {
                            assert_eq!(pixel(&rest_gpu, w, x, y), pixel(&again, w, x, y));
                        }
                    }
                    // A focused title row reveals again, without changing group-hover state.
                    point(&mut s, tb.x + 200, tb.y + 14);
                    let (_, entered, _) = compare(&s, &mut g, scale, "title-bar re-entry");
                    for roi in &rois {
                        for &(x, y) in roi {
                            assert_eq!(pixel(&shown_gpu, w, x, y), pixel(&entered, w, x, y));
                        }
                    }
                    focus(&mut s, false);
                    assert!(!s.windows[&ID].focused);
                    let (_, inactive, _) = compare(&s, &mut g, scale, "inactive title presence");
                    point(&mut s, tb.x + 200, tb.y + 40);
                    let (_, inactive_rest, _) = compare(&s, &mut g, scale, "inactive rest");
                    for roi in &rois {
                        for &(x, y) in roi {
                            assert_eq!(
                                pixel(&inactive, w, x, y),
                                pixel(&inactive_rest, w, x, y),
                                "inactive title presence cannot reveal glyphs"
                            );
                        }
                    }
                    // Group hover reveals all three glyphs even on an inactive window.
                    let r = ssd::button_rects(&s.windows[&ID])[2];
                    point(&mut s, r.x + r.width as i32 / 2, r.y + r.height as i32 / 2);
                    let (_, hover, _) = compare(&s, &mut g, scale, "inactive group hover");
                    for mask in &masks {
                        assert!(
                            mask.iter().any(|&(x, y)| {
                                let a = pixel(&inactive_rest, w, x, y);
                                let b = pixel(&hover, w, x, y);
                                (0..3).any(|c| b[c].saturating_sub(a[c]) > 10)
                            }),
                            "hover must show each glyph"
                        );
                    }
                    export(
                        &s,
                        scale,
                        dark,
                        unified,
                        maximized,
                        "inactive-hover",
                        &hover,
                    );
                    point(&mut s, tb.x + 200, tb.y + 40);
                    let (_, left, _) = compare(&s, &mut g, scale, "inactive group exit");
                    for roi in &rois {
                        for &(x, y) in roi {
                            assert_eq!(pixel(&inactive_rest, w, x, y), pixel(&left, w, x, y));
                        }
                    }
                    export(&s, scale, dark, unified, maximized, "inactive-rest", &left);
                }
            }
        }
    }
    if let Ok(dir) = std::env::var("BL1333_RENDER_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join("measurements.json"),
            serde_json::to_vec_pretty(&measurements).unwrap(),
        )
        .unwrap();
    }
}
