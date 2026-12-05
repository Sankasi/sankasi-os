//! BL1254: inspect actual native GL split-divider pixels, including damage lifecycle.
use super::*;
use crate::{state::WindowId, windows};
use sankasi_pane::TileZone;

const A: WindowId = WindowId(12540);
const B: WindowId = WindowId(12541);

fn fill(s: &mut CompositorState) {
    for ws in s.windows.values_mut() {
        ws.client_pixels = Some(ClientBufferPixels {
            width: ws.geometry.width,
            height: ws.geometry.height,
            scale: 1,
            pixels: [20, 20, 20, 255].repeat((ws.geometry.width * ws.geometry.height) as usize),
        });
        ws.client_seq = crate::state::next_commit();
        ws.focus_t = None;
        ws.focus_from = None;
        ws.map_anim_start = None;
    }
    s.motion.active.clear();
    s.motion.ghosts.clear();
}
fn scene(scale: u32, dark: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (960 * scale, 540 * scale),
        scale: scale as f64,
        ..Default::default()
    });
    s.windows_dark = dark;
    s.display_modes.reduced_motion = true;
    s.display_modes.reduced_transparency = true;
    s.cursor_position = (900., 500.);
    for (id, zone) in [(A, TileZone::LeftHalf), (B, TileZone::RightHalf)] {
        windows::add_window(&mut s, id, "Tiled window".into(),
            Rect { x: 80, y: 80, width: 400, height: 300 }, "bl1254.fixture".into());
        s.windows.get_mut(&id).unwrap().chrome = true;
        windows::snap_to_tile(&mut s, id, zone).unwrap();
    }
    fill(&mut s);
    s
}
fn pixel(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    px[((y * w + x) * 4) as usize..((y * w + x) * 4 + 4) as usize].try_into().unwrap()
}
fn save(name: &str, w: u32, h: u32, px: &[u8]) {
    if let Ok(root) = std::env::var("SANKASI_BL1254_EVIDENCE_DIR") {
        std::fs::create_dir_all(&root).unwrap();
        image::save_buffer(std::path::Path::new(&root).join(name), px, w, h, image::ColorType::Rgba8).unwrap();
    }
}
fn check(g: &mut GpuCompositor, s: &CompositorState, scale: u32, label: &str) -> Vec<u8> {
    let before = g.layered_frames;
    g.frame(s, true, 0).unwrap();
    assert_eq!(g.layered_frames, before + 1, "must exercise native GPU layers, not CPU fallback");
    let actual = g.read_offscreen().unwrap();
    let expected = capture_screenshot(s).unwrap();
    let (w, h) = s.output.physical_size;
    let x = (s.windows[&A].geometry.x + s.windows[&A].geometry.width as i32) as u32 * scale;
    let mut max_channel_error = 0;
    for y in [42, 160, 400] {
        for dx in 0..scale {
            let gpu = pixel(&actual, w, x + dx, y * scale);
            let cpu = pixel(&expected, w, x + dx, y * scale);
            max_channel_error = max_channel_error.max((0..3).map(|c| gpu[c].abs_diff(cpu[c])).max().unwrap());
            assert!((0..3).all(|c| gpu[c].abs_diff(cpu[c]) <= 2),
                "{label}/{scale}x seam at ({},{}) GPU={gpu:?} CPU={cpu:?}", x + dx, y * scale);
        }
    }
    // Actual content-row pixels must contain one logical-pixel separator,
    // with enough contrast to avoid merging identical dark neighbouring clients.
    let left = pixel(&actual, w, x - 3 * scale, 300 * scale);
    let right = pixel(&actual, w, x + 3 * scale, 300 * scale);
    assert_eq!(left, right);
    let changed = (x - 2 * scale..x + 3 * scale)
        .filter(|&xx| pixel(&actual, w, xx, 300 * scale) != left).count();
    assert_eq!(changed, scale as usize, "exactly one logical pixel, no stretched gap");
    let seam = pixel(&actual, w, x, 300 * scale);
    assert!((0..3).map(|c| seam[c].abs_diff(left[c]) as u32).sum::<u32>() >= 90,
        "divider must visibly separate dark content: {seam:?} against {left:?}");
    if crate::window_acrylic::enabled() {
        // BL4415 (design, 5 Dec, docs/design/window-acrylic/spec.md "Tiled title bars"): over the acrylic the shared edge differs from EACH
        // title bar beside it by a channel sum of at least 30, in both looks, glass and opaque fallback
        let edge = pixel(&actual, w, x, 42 * scale);
        for side in [pixel(&actual, w, x - 3 * scale, 42 * scale), pixel(&actual, w, x + 3 * scale, 42 * scale)] {
            assert!((0..3).map(|c| edge[c].abs_diff(side[c]) as u32).sum::<u32>() >= 30,
                "{label}: title bars need a visible shared edge: {edge:?} against {side:?}");
        }
    } else if s.windows_dark {
        let chrome = pixel(&actual, w, x - 3 * scale, 42 * scale);
        let edge = pixel(&actual, w, x, 42 * scale);
        assert!((0..3).map(|c| edge[c].abs_diff(chrome[c]) as u32).sum::<u32>() >= 60,
            "dark title bars need a visible shared edge: {edge:?} against {chrome:?}");
    }
    eprintln!("BL1254 {label}/{scale}x: seam_x={x}, width={changed}, rgb={seam:?}, max_cpu_error={max_channel_error}");
    save(&format!("{label}-{scale}x-gpu.png"), w, h, &actual);
    save(&format!("{label}-{scale}x-cpu.png"), w, h, &expected);
    actual
}

#[test]
#[serial_test::serial(gpu)]
fn bl1254_native_gpu_shared_divider_matches_cpu_and_survives_drag_and_removal() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback); the acrylic's version follows
    crate::window_acrylic::set_enabled_for_test(false);
    bl1254_body(&[true]);
}

/// BL4415 (window acrylic on, the shipped default; design 5 Dec): the shared divider of tiled windows over the acrylic title bars, under the
/// opaque fallback (Reduce transparency, as the scene has it) and over the glass: GPU = CPU, one logical pixel, and a channel sum of at
/// least 30 from each title bar beside it (dark opaque fallback: the divider [63,66,74]).
#[test]
#[serial_test::serial(gpu)]
fn bl4415_tiled_title_bars_keep_a_visible_shared_edge_over_the_acrylic() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl1254_body(&[true, false]);
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl1254_body(reduced_transparency: &[bool]) {
    let _home = crate::home_guard();
    for &rt in reduced_transparency {
    for scale in [1, 2] {
        let (w, h) = (960 * scale, 540 * scale);
        let mut g = gpu(w, h).expect("BL1254 requires actual headless EGL output");
        g.whole_every = std::time::Duration::from_secs(3600);
        for dark in [true, false] {
            let mut s = scene(scale, dark);
            s.display_modes.reduced_transparency = rt;
            let theme = format!("{}{}", if dark { "dark" } else { "light" }, if rt { "" } else { "-glass" });
            let first = check(&mut g, &s, scale, &format!("{theme}-initial"));
            let old_x = (s.windows[&A].geometry.x + s.windows[&A].geometry.width as i32) as u32 * scale;
            windows::drag_divider(&mut s, A, 620);
            fill(&mut s);
            let moved = check(&mut g, &s, scale, &format!("{theme}-dragged"));
            assert_ne!(pixel(&first, w, old_x, 300 * scale), pixel(&moved, w, old_x, 300 * scale), "old seam must be repainted after drag");
            let seam_x = (s.windows[&A].geometry.x + s.windows[&A].geometry.width as i32) as u32 * scale;
            // A minimized partner must not leave a bright seam on the desktop.
            s.windows.get_mut(&B).unwrap().minimized = true;
            g.frame(&s, true, 0).unwrap();
            let hidden = g.read_offscreen().unwrap();
            let cpu_hidden = capture_screenshot(&s).unwrap();
            let a = pixel(&hidden, w, seam_x, 300 * scale);
            let b = pixel(&cpu_hidden, w, seam_x, 300 * scale);
            assert!((0..3).all(|c| a[c].abs_diff(b[c]) <= 2), "hidden split must not draw a divider: {a:?} vs {b:?}");
            save(&format!("{theme}-hidden-{scale}x-gpu.png"), w, h, &hidden);
            s.windows.get_mut(&B).unwrap().minimized = false;
            g.frame(&s, true, 0).unwrap();
            // End the split without changing client buffers: only the divider item
            // vanishes, so its own damage must erase the cached line.
            s.pane.end_split(A.0);
            g.frame(&s, true, 0).unwrap();
            let damaged = g.last_damage.as_ref().expect("split removal must use partial damage, not a whole-frame refresh");
            assert!(damaged.iter().any(|r| seam_x as i32 >= r.x && (seam_x as i32) < r.x + r.width as i32
                && (300 * scale) as i32 >= r.y && ((300 * scale) as i32) < r.y + r.height as i32),
                "old divider must be included in damage: {damaged:?}");
            let gone = g.read_offscreen().unwrap();
            let cpu = capture_screenshot(&s).unwrap();
            for y in [42, 160, 400] {
                let a = pixel(&gone, w, seam_x, y * scale);
                let b = pixel(&cpu, w, seam_x, y * scale);
                assert!((0..3).all(|c| a[c].abs_diff(b[c]) <= 2), "removed seam must damage old pixels: GPU={a:?} CPU={b:?}");
            }
            save(&format!("{theme}-removed-{scale}x-gpu.png"), w, h, &gone);
        }
    }
    }
}
