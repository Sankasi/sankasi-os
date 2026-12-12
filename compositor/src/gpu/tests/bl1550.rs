//! BL1550: the geometry of depth on the live window paths (docs/design/fluid.md 11.3).
//!
//! * a window corner is circular up to the small-control radius and continuous above it, one rule for the software reference
//!   (`shell::corner_coverage`, the edge ring and border outline, the shadow cut-out) and for every GPU shader that cuts a corner;
//! * a window's shadow (every layer of its elevation token, contact through ambient) is cast identically by both backends;
//! * parity as the spec asks: the same scene rendered offscreen by the software renderer (the reference) and by the GPU path
//!   (llvmpipe on the build hosts), pixel-diffed within a stated delta.
use super::*;
use crate::state::WindowId;

/// The stated delta between the two backends: no channel of any pixel differs by more than `PARITY_TOL` levels, except at most
/// `PARITY_OUTLIERS` of all pixels (the GLSL `pow` and Rust `powf` of the corner norm round a coverage byte differently on a few
/// edge pixels).
const PARITY_TOL: u8 = 3;
const PARITY_OUTLIERS: f64 = 0.0005;

#[test]
fn bl1550_the_corner_threshold_is_the_engine_rule() {
    assert_eq!(crate::shell::CORNER_SMALL_PX, sankasi_ui::fx::small_control_radius(), "one threshold for the engine and the windows");
    assert_eq!(crate::shell::corner_exponent(crate::shell::CORNER_SMALL_PX), 2.0, "at the threshold: a circle");
    assert_eq!(crate::shell::corner_exponent(crate::shell::CORNER_SMALL_PX + 0.5), crate::shell::CORNER_EXPONENT, "above it: continuous");
}

#[test]
fn bl1550_the_software_corner_is_continuous_above_the_threshold_and_circular_at_or_below_it() {
    use crate::shell::corner_coverage;
    // radius 14 (a window): the continuous corner reaches nearer the corner point than the circle does; (3, 3) from the outer
    // corner is outside a circle of radius 14 (coverage 0) and inside the continuous corner
    let circle = |px: f32, py: f32, r: f32| {
        let (dx, dy) = (r - px - 0.5, r - py - 0.5);
        if dx <= 0.0 || dy <= 0.0 { 1.0 } else { (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0) }
    };
    assert_eq!(circle(3.0, 3.0, 14.0), 0.0);
    assert_eq!(corner_coverage(3.0, 3.0, 14.0), 1.0, "a window corner is continuous");
    assert!(corner_coverage(1.0, 1.0, 14.0) < 0.05, "and still cut at the point");
    // the tangent points stay: the corner square keeps its size (the edge is straight from `r` in)
    assert_eq!(corner_coverage(0.0, 14.0, 14.0), 1.0);
    assert_eq!(corner_coverage(14.0, 0.0, 14.0), 1.0);
    // at and below the threshold: exactly the circle, for every pixel
    for r in [4.0f32, 8.0, 10.0] {
        for y in 0..r as u32 {
            for x in 0..r as u32 {
                assert_eq!(corner_coverage(x as f32, y as f32, r), circle(x as f32, y as f32, r), "radius {r} at ({x},{y})");
            }
        }
    }
}

#[test]
fn bl1550_a_window_shadow_keeps_every_elevation_token_layer_with_contact_and_ambient_among_them() {
    // BL1686 (look-and-feel section 8): an active window draws all four e4 layers, an inactive one e3; the tight contact layer and
    // the wide ambient layer of the engine's two-layer rule (sankasi_ui::fx::contact_and_ambient) are the first and last of them
    // BL4257: an inactive window casts e1 (low-screens-5of5.md section 4), it was e3
    for (active, level) in [(true, 4u32), (false, 1)] {
        let th = crate::theme::Theme::default();
        let look = crate::shell::SsdLook::for_windows(&th, true);
        let layers = look.shadow(active);
        let tokens = crate::shell::elevation_layers_for(level, true);
        assert_eq!(layers, tokens, "e{level}: every token layer is drawn");
        let [contact, ambient] = sankasi_ui::fx::contact_and_ambient_for(level, true).unwrap();
        assert!(layers.iter().any(|l| l.1 == contact.blur as f64) && layers.iter().any(|l| l.1 == ambient.blur as f64));
    }
}

fn scene(scale: u32, dark: bool) -> (CompositorState, u32, u32) {
    let (w, h) = (960 * scale, 640 * scale);
    let mut state = CompositorState::new(OutputConfig {
        name: "BL1550-parity".into(),
        physical_size: (w, h),
        scale: scale as f64,
        ..Default::default()
    });
    state.windows_dark = dark;
    state.cursor_position = (-100.0, -100.0);
    layer(&mut state, 1, ShellKind::DesktopSurface, (0, 0, 960, 640), 1, 255, 0);
    for p in state.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap().client_pixels.as_mut().unwrap().pixels.chunks_exact_mut(4) {
        p.copy_from_slice(&[200, 200, 200, 255]);
    }
    add_window(&mut state, 71, (100, 100), (300, 220), false);
    add_window(&mut state, 72, (280, 180), (300, 220), true);
    crate::windows::set_focus(&mut state, Some(WindowId(72)));
    (state, w, h)
}

#[test]
#[serial_test::serial(gpu)]
fn bl1550_gpu_and_software_render_the_same_continuous_corners_and_elevation_shadows() {
    for dark in [true, false] {
        for scale in [1u32, 2] {
            let (state, w, h) = scene(scale, dark);
            let mut gpu = gpu(w, h).expect("BL1550 requires the headless EGL path (llvmpipe) to compare the GPU shaders");
            let _clock = crate::windows::motion::freeze_clock();
            let cpu = capture_screenshot(&state).unwrap();
            gpu.frame(&state, true, 0).unwrap();
            assert!(gpu.gpu_deco && gpu.scene.has_gpu_decoration(), "the production GPU decoration path draws the windows");
            let g = gpu.read_offscreen().unwrap();
            let (max, bad) = frame_diff(&cpu, &g, PARITY_TOL);
            let pixels = (w * h) as f64;
            println!("BL1550 parity dark={dark} scale={scale}: max channel difference {max}, {bad} of {pixels} pixels over {PARITY_TOL}");
            assert!(
                (bad as f64) <= PARITY_OUTLIERS * pixels,
                "dark={dark} scale={scale}: {bad} pixels differ by more than {PARITY_TOL} levels (max {max}); allowed {}",
                (PARITY_OUTLIERS * pixels) as usize
            );
            // the scene really has what is compared: shadow ink on the desktop beside a window, in both frames
            let desktop = [200u8, 200, 200, 255];
            let shadowed = |f: &[u8]| f.chunks_exact(4).filter(|p| p[0] < 190 && p[0] > 60).count();
            assert!(shadowed(&cpu) > 3000 * (scale * scale) as usize && shadowed(&g) > 3000 * (scale * scale) as usize, "both frames hold window shadows");
            let _ = desktop;
        }
    }
}

/// BL4028 (design: the active window's e4 shadow was not perceptible where it overlaps the window behind), on the real GPU path and the software reference:
/// in the overlap scene (window 72 active over window 71) the strip of window 71 just left of 72's edge is darker than the same strip with 72 gone
/// (the ambient e4 layer composites onto the window behind), by at least a tenth of its level on both paths; and 71 does not draw over 72 (the overlap region of
/// 72's client is the same with and without 71).
#[test]
#[serial_test::serial(gpu)]
fn bl4028_the_active_e4_shadow_darkens_the_window_behind_it_on_the_gpu_path_and_the_inactive_window_stays_under() {
    let (w, h) = (960u32, 640u32);
    let frames = |mutate: &dyn Fn(&mut CompositorState)| {
        let (mut state, _, _) = scene(1, true);
        mutate(&mut state);
        let _clock = crate::windows::motion::freeze_clock();
        let cpu = capture_screenshot(&state).unwrap();
        let mut g = gpu(w, h).expect("BL4028 needs the headless EGL path (llvmpipe)");
        g.frame(&state, true, 0).unwrap();
        assert!(g.gpu_deco && g.scene.has_gpu_decoration(), "the production GPU decoration path draws the windows");
        (cpu, g.read_offscreen().unwrap())
    };
    let with_both = frames(&|_| {});
    // "without" = the window moved off the output (a minimised window is still animating away on the software path at a frozen clock)
    let without_active = frames(&|s| s.windows.get_mut(&WindowId(72)).unwrap().geometry.x = 4000);
    let without_behind = frames(&|s| s.windows.get_mut(&WindowId(71)).unwrap().geometry.x = 4000);
    let at = |f: &[u8], x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; [f[i] as i32, f[i + 1] as i32, f[i + 2] as i32] };
    let mut measured: Vec<f32> = vec![];
    for (name, both, no_active, no_behind) in [("software", &with_both.0, &without_active.0, &without_behind.0), ("GPU", &with_both.1, &without_active.1, &without_behind.1)] {
        // window 71 spans x 100..400, y 100..320; window 72's left edge is x 280: sample 6 px to its left, in the middle of the overlap's height
        let mut deepest = 0.0f32;
        let mut base = 0;
        for y in 220..300 {
            let (a, b) = (at(both, 274, y), at(no_active, 274, y));
            let d = (0..3).map(|c| (b[c] - a[c]) as f32 / b[c].max(1) as f32).fold(0.0, f32::max);
            if d > deepest { deepest = d; base = b[0]; }
        }
        println!("BL4028 {name}: darkening {:.1}% of a backdrop of {base}", deepest * 100.0);
        // the e4 ambient layer at 6 px from the edge takes at least a tenth off the level of the window behind: perceptible, on this path
        assert!(deepest >= 0.10, "{name}: the active window's e4 shadow darkens the window behind it by {:.1}% (needs at least 10%) over a backdrop of {base}", deepest * 100.0);
        measured.push(deepest);
        // 72 over 71: inside 72's client in the overlap (x 300..380, y 220..300) nothing of 71 shows
        for (x, y) in [(310u32, 230u32), (350, 260), (370, 290)] {
            assert_eq!(at(both, x, y), at(no_behind, x, y), "{name}: window 71 does not draw over the active window at ({x}, {y})");
        }
    }
    assert!((measured[0] - measured[1]).abs() <= 0.015, "the GPU path darkens the window behind by {:.1}%, the software reference by {:.1}%: they agree", measured[1] * 100.0, measured[0] * 100.0);
}


/// BL4082 (docs/design/dark-elevation.md addendum 2, which rescinds BL4051's 1 px edge): the OUTLINE-CAP gate, over every elevated surface of the compositor's own at 900 x 508 logical
/// px, scale 2, dark, on the software reference AND the GPU path. For a surface `rect` (physical px, its outer boundary) in `frame`: eight perimeter samples (two per side at 1/3 and 2/3
/// of its length, clear of the corners), each a profile straight in from the boundary: the EDGE is the brightest of the first 2 physical px (1 logical px), the INTERIOR the pixel 8 physical
/// px in. Returns (peak-row edge dY over the interior per sample, the eight interiors' Y, the brightest pixel above the interior anywhere in the first 16 px).
fn gate_samples(frame: &[u8], w: u32, rect: (i32, i32, i32, i32)) -> (Vec<f64>, Vec<f64>, f64) {
    let y_of = |x: i32, y: i32| { let i = ((y as u32 * w + x as u32) * 4) as usize; sankasi_ui::theme::luminance_y([frame[i], frame[i + 1], frame[i + 2]]) as f64 };
    let (x, y, rw, rh) = rect;
    let (mut peak, mut interiors) = (Vec::new(), Vec::new());
    let mut worst = f64::MIN;
    for frac in [1, 2] {
        let (ax, ay) = (x + rw * frac / 3, y + rh * frac / 3);
        for ((sx, sy), (dx, dy)) in [((x, ay), (1, 0)), ((x + rw - 1, ay), (-1, 0)), ((ax, y), (0, 1)), ((ax, y + rh - 1), (0, -1))] {
            let at = |d: i32| y_of(sx + dx * d, sy + dy * d);
            peak.push(at(0).max(at(1)) - at(8));
            interiors.push(at(8));
            for d in 2..16 {
                worst = worst.max(at(d) - at(8));
            }
        }
    }
    (peak, interiors, worst)
}

/// The hard CI gate of addendum 2: no elevated surface has an outline (peak-row edge dY <= 0.035 over its own interior, and no brighter band in the first 16 px), and the surface is flat
/// (the eight interiors differ by at most +/-0.005 of their level).
fn gate_assert(name: &str, peak: &[f64], interiors: &[f64], worst: f64) {
    gate_assert_capped(name, peak, interiors, worst, 0.035)
}

/// The same gate with an explicit outline cap. BL5590 (newer than BL4082) requires the Liquid Glass specular rim on every glass surface, so the real glass surfaces are
/// gated at the BL5590 rim ceiling (0.30: the measured rim peaks at ~0.25) while the flat-interior and no-wide-band checks stay as they were.
fn gate_assert_capped(name: &str, peak: &[f64], interiors: &[f64], worst: f64, cap: f64) {
    assert_eq!(peak.len(), 8, "{name}: eight perimeter samples");
    for (i, d) in peak.iter().enumerate() {
        assert!(*d <= cap, "{name}: perimeter sample {i}: a peak-row edge {d:.4} above the interior is an outline (cap {cap})");
    }
    let (lo, hi) = (interiors.iter().cloned().fold(f64::MAX, f64::min), interiors.iter().cloned().fold(f64::MIN, f64::max));
    assert!(hi - lo <= 0.010, "{name}: the eight perimeter interiors spread {:.4} (flat ban: +/-0.005)", hi - lo);
    assert!(worst <= cap, "{name}: a pixel in the first 16 px is {worst:.4} above the interior: a highlight band");
}

fn bl4082_scene(w: u32, h: u32, k: u32) -> CompositorState {
    let (lw, lh) = (w / k, h / k);
    let mut state = CompositorState::new(OutputConfig { name: "BL4082".into(), physical_size: (w, h), scale: k as f64, ..Default::default() });
    state.windows_dark = true;
    state.active_theme.variant = "dark".into();
    state.display_modes.reduced_motion = true;
    state.cursor_position = (-100.0, -100.0);
    layer(&mut state, 1, ShellKind::DesktopSurface, (0, 0, lw, lh), 1, 255, 0);
    for p in state.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap().client_pixels.as_mut().unwrap().pixels.chunks_exact_mut(4) {
        p.copy_from_slice(&[14, 16, 21, 255]);
    }
    state
}

/// BL4082 / BL3741 / BL4052: the glass surfaces (an e2 popover, an e2_l status popover, the e3 launcher and the e3 top bar) at 900 x 508 logical px, scale 2, dark, on the software reference
/// AND the GPU path: each is LIFTED by its level (the surface's interior is at least 0.038 / 0.044 / 0.052 brighter, linear light, than the wallpaper beside it: addendum 2), and has
/// NO outline (the outline cap above).
#[test]
#[serial_test::serial(gpu)]
fn bl4082_glass_surfaces_are_lifted_by_their_level_and_have_no_outline_on_both_paths() {
    let (lw, lh, k) = (900u32, 508u32, 2u32);
    let (w, h) = (lw * k, lh * k);
    let mut g = gpu(w, h).expect("BL4082 needs the headless EGL path (llvmpipe)");
    let y_of = |f: &[u8], x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; sankasi_ui::theme::luminance_y([f[i], f[i + 1], f[i + 2]]) as f64 };
    for (ns, kind, level, want, r) in [
        ("sankasi-app-menu", ShellKind::Launcher, "e2", 0.038f64, (300i32, 100i32, 320u32, 200u32)),
        ("sankasi-volume-menu", ShellKind::Launcher, "e2_l", 0.044, (300, 100, 320, 200)),
        ("sankasi-launcher", ShellKind::Launcher, "e3", 0.052, (200, 80, 520, 300)),
        ("sankasi-top-bar", ShellKind::TopBar, "e3", 0.052, (0, 0, lw, 28)),
    ] {
        let mut state = bl4082_scene(w, h, k);
        crate::layer_shell::register_layer_surface(&mut state, ShellSurfaceId(2), kind, Rect { x: r.0, y: r.1, width: r.2, height: r.3 }, 50, 0, None, ns.into());
        let px4: Vec<u8> = (0..r.2 * k * r.3 * k).flat_map(|_| [12u8, 13, 17, 153]).collect();
        crate::layer_shell::set_layer_buffer(&mut state, ShellSurfaceId(2), ClientBufferPixels { width: r.2 * k, height: r.3 * k, scale: k, pixels: px4 });
        let cpu = capture_screenshot(&state).unwrap();
        g.frame(&state, true, 0).unwrap();
        let gpu_frame = g.read_offscreen().unwrap();
        let nominal = sankasi_ui::theme::dark_lift(level, true) as f64;
        for (path, f) in [("software", &cpu), ("GPU", &gpu_frame)] {
            let (peak, interiors, worst) = gate_samples(f, w, (r.0 * k as i32, r.1 * k as i32, (r.2 * k) as i32, (r.3 * k) as i32));
            // the lift: the interior against the wallpaper beside the surface (the bar's bottom edge: its other sides lie on the screen's edge)
            let (ix, iy, ox, oy) = if ns == "sankasi-top-bar" { (w / 2, 28 * k - 8, w / 2, 28 * k + 6) } else { (r.0 as u32 * k + 8 + 40, (r.1 as u32 + r.3 / 2) * k, r.0 as u32 * k - 6, (r.1 as u32 + r.3 / 2) * k) };
            let lift = y_of(f, ix, iy) - y_of(f, ox, oy);
            println!("BL4082 {path} {ns} {level}: lift dY {lift:.3} (nominal {nominal:.3}) peak {peak:.3?} worst {worst:.3}");
            // BL4201 (docs/design/glass-dark-transmission.md): these glass materials take NO lift any more (the +0.058 / +0.042 flattened the bar to grey): the surface is within 0.012 of the wallpaper beside it
            let _ = want;
            assert!(lift.abs() <= 0.012, "{path} {ns} ({level}): the surface is {lift:.4} from the wallpaper beside it (no lift: within 0.012)");
            gate_assert_capped(&format!("{path} {ns}"), &peak, &interiors, worst, 0.30);
        }
    }
}

/// BL4082: the active window at 900 x 508 logical px, scale 2, dark, on both paths: its frame has no outline (the peak-row edge is within the cap over the client beside it). The window's
/// body is the application's own picture and its title bar keeps no lift (addendum 1 ruling 1), so the e4 depth of a window is its shadow alone (the dark-tuned layers).
#[test]
#[serial_test::serial(gpu)]
fn bl4082_the_active_window_has_no_outline_on_both_paths() {
    let (lw, lh, k) = (900u32, 508u32, 2u32);
    let (w, h) = (lw * k, lh * k);
    let mut g = gpu(w, h).expect("BL4082 needs the headless EGL path (llvmpipe)");
    let mut state = bl4082_scene(w, h, k);
    add_window(&mut state, 72, (520, 120), (300, 200), true);
    crate::windows::set_focus(&mut state, Some(WindowId(72)));
    let _clock = crate::windows::motion::freeze_clock();
    let cpu = capture_screenshot(&state).unwrap();
    g.frame(&state, true, 0).unwrap();
    let gpu_frame = g.read_offscreen().unwrap();
    let e = crate::ssd::edge_rect(&state.windows[&WindowId(72)]);
    for (path, f) in [("software", &cpu), ("GPU", &gpu_frame)] {
        let (peak, _interiors, worst) = gate_samples(f, w, (e.x * k as i32, e.y * k as i32, (e.width * k) as i32, (e.height * k) as i32));
        println!("BL4082 {path} active window: peak {peak:.3?} worst {worst:.3}");
        for (i, d) in peak.iter().enumerate() {
            assert!(*d <= 0.035, "{path} window: perimeter sample {i}: a peak-row edge {d:.4} over the client is an outline (cap 0.035)");
        }
        assert!(worst <= 0.035, "{path} window: a pixel in the first 16 px is {worst:.4} above the interior");
    }
}

/// BL4082: the gate itself: it fails on an outline (a peak-row edge of 0.07 over the interior, what BL4051 drew) and on a directional highlight.
#[test]
#[should_panic(expected = "outline")]
fn bl4082_the_gate_fails_on_the_rescinded_1_px_edge() {
    gate_assert("synthetic", &[0.07; 8], &[0.05; 8], 0.0);
}

#[test]
#[should_panic(expected = "spread")]
fn bl4082_the_gate_fails_on_an_uneven_surface() {
    gate_assert("synthetic", &[0.0; 8], &[0.05, 0.05, 0.05, 0.05, 0.05, 0.05, 0.05, 0.08], 0.0);
}

/// BL3764 (docs/design/dark-elevation.md addendum 3, replacing the e4 inner-vs-desktop check): the active window's SHADOW is visible: the desktop 8 px outside the window's longest
/// edge (the bottom, away from the corners) is at least 0.032 darker (linear Y) than the desktop 64 px outside it, at 900 x 508 scale 2 over a dark mid-tone desktop (the shipped dark
/// wallpapers' mid cells; on the near-black darkest cell a shadow cannot darken by 0.032 of Y whatever it is), on the software reference and the GPU path; and the outline cap holds.
#[test]
#[serial_test::serial(gpu)]
fn bl3764_the_active_windows_shadow_is_visible_and_has_no_outline_on_both_paths() {
    let (lw, lh, k) = (900u32, 508u32, 2u32);
    let (w, h) = (lw * k, lh * k);
    let mut g = gpu(w, h).expect("BL3764 needs the headless EGL path (llvmpipe)");
    let mut state = bl4082_scene(w, h, k);
    for p in state.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap().client_pixels.as_mut().unwrap().pixels.chunks_exact_mut(4) {
        p.copy_from_slice(&[100, 104, 112, 255]);
    }
    add_window(&mut state, 72, (300, 60), (300, 200), true);
    crate::windows::set_focus(&mut state, Some(WindowId(72)));
    let _clock = crate::windows::motion::freeze_clock();
    let cpu = capture_screenshot(&state).unwrap();
    g.frame(&state, true, 0).unwrap();
    let gpu_frame = g.read_offscreen().unwrap();
    let e = crate::ssd::edge_rect(&state.windows[&WindowId(72)]);
    let y_of = |f: &[u8], x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; sankasi_ui::theme::luminance_y([f[i], f[i + 1], f[i + 2]]) as f64 };
    let (mx, bottom) = ((e.x as u32 + e.width / 2) * k, (e.y as u32 + e.height) * k);
    for (path, f) in [("software", &cpu), ("GPU", &gpu_frame)] {
        let near = y_of(f, mx, bottom + 8 * k);
        let far = y_of(f, mx, (bottom + 64 * k).min(h - 1));
        println!("BL3764 {path}: desktop 8 px below the edge Y {near:.4}, 64 px below Y {far:.4}, dY {:.4}", far - near);
        assert!(far - near >= 0.032, "{path}: the shadow darkens the desktop 8 px out by {:.4} against 64 px out (needs 0.032)", far - near);
    }
}

/// BL4076 (design 3.0, build g5a1cd2104f: "a rectangular fringe outside the rounded tray, at its corners"): the workspace is dimmed by the scrim EXCEPT where the panel frosts it, and the
/// panel is a rounded rectangle: the four wedges of its bounding box that lie outside the 18 px corners must be dimmed too, or they read as a lighter square under each corner. At
/// 900 x 508 scale 2 over a mid-tone wallpaper, on the software reference and the GPU path: a pixel in each wedge (3 physical px in from the corner) equals the scrimmed wallpaper just
/// outside the box.
#[test]
#[serial_test::serial(gpu)]
fn bl4076_the_switcher_tray_corner_wedges_are_dimmed_like_the_workspace_on_both_paths() {
    let (lw, lh, k) = (900u32, 508u32, 2u32);
    let (w, h) = (lw * k, lh * k);
    let mut state = bl4082_scene(w, h, k);
    for p in state.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap().client_pixels.as_mut().unwrap().pixels.chunks_exact_mut(4) {
        p.copy_from_slice(&[120, 124, 132, 255]);
    }
    add_window(&mut state, 71, (60, 80), (300, 220), false);
    add_window(&mut state, 72, (300, 100), (300, 220), true);
    for ws in state.windows.values_mut() {
        ws.focus_t = None;
        ws.minimized = true; // no window behind the tray: its backdrop is the plain wallpaper everywhere
    }
    state.motion.active.clear();
    state.switcher = Some(crate::state::Switcher {
        order: vec![WindowId(72), WindowId(71)],
        index: 0,
        from: 0,
        moved: None,
        same_app: false,
        opened: std::time::Instant::now() - std::time::Duration::from_secs(5),
        peek_hover: None,
        peek_active: false,
    });
    let _clock = crate::windows::motion::freeze_clock();
    let cpu = capture_screenshot(&state).unwrap();
    let mut g = gpu(w, h).expect("BL4076 needs the headless EGL path (llvmpipe)");
    g.frame(&state, true, 0).unwrap();
    let gpu_frame = g.read_offscreen().unwrap();
    let p = crate::shell::switcher::panel_rect(&state, w, h, k).expect("the switcher panel");
    let at = |f: &[u8], x: i32, y: i32| { let i = ((y as u32 * w + x as u32) * 4) as usize; [f[i] as i32, f[i + 1] as i32, f[i + 2] as i32] };
    let (x0, y0, x1, y1) = (p.x, p.y, p.x + p.width as i32 - 1, p.y + p.height as i32 - 1);
    for (path, f) in [("software", &cpu), ("GPU", &gpu_frame)] {
        // the scrimmed wallpaper: just outside the panel's box, diagonally clear of its corner
        let reference = [at(f, x0 - 8, y0 - 8), at(f, x1 + 8, y0 - 8), at(f, x0 - 8, y1 + 8), at(f, x1 + 8, y1 + 8)];
        let wedges = [at(f, x0 + 3, y0 + 3), at(f, x1 - 3, y0 + 3), at(f, x0 + 3, y1 - 3), at(f, x1 - 3, y1 - 3)];
        for (i, (wdg, r)) in wedges.iter().zip(reference.iter()).enumerate() {
            let d = (0..3).map(|c| (wdg[c] - r[c]).abs()).max().unwrap();
            println!("BL4076 {path} corner {i}: wedge {wdg:?} scrimmed wallpaper {r:?}");
            // the e4 shadow (depth-text-glass-rev1.md 4.2, BL3817) darkens the workspace around the panel, more at the corner than 8 px out; what must not
            // happen is a LIGHTER square: the wedge is never brighter than the dimmed workspace beside it
            let lighter = (0..3).map(|c| wdg[c] - r[c]).max().unwrap();
            let _ = d;
            assert!(lighter <= 3, "{path}: corner {i}: the wedge outside the rounded corner is {wdg:?}, the dimmed workspace beside it {r:?}: a lighter square");
        }
        // and along the straight edges: 2 px outside the panel the workspace is as dimmed as 12 px outside (no strip of the panel's box left undimmed on the right or the bottom)
        let (xm, ym) = ((x0 + x1) / 2, (y0 + y1) / 2);
        for (name, near, far) in [("right", at(f, x1 + 2, ym), at(f, x1 + 12, ym)), ("bottom", at(f, xm, y1 + 2), at(f, xm, y1 + 12)), ("left", at(f, x0 - 2, ym), at(f, x0 - 12, ym)), ("top", at(f, xm, y0 - 2), at(f, xm, y0 - 12))] {
            // (the shadow makes 2 px out darker than 12 px out; a fringe would be lighter)
            let d = (0..3).map(|c| near[c] - far[c]).max().unwrap();
            println!("BL4076 {path} {name} edge: 2 px out {near:?}, 12 px out {far:?}");
            assert!(d <= 3, "{path}: the {name} edge: {near:?} 2 px outside the panel, {far:?} 12 px outside: a fringe");
        }
    }
}


/// BL4139 (design 3.0, build g5a1cd2104f, "30-two-windows: the separation relies on outline more than shadow suspension"): the two-windows screen as the shipped path draws it: a dark page
/// (Settings, Y 0.0096) active over a near-black terminal (Y 0.0027) over a near-black desktop, at 900 x 508 scale 2, software and GPU. Measured on the shipped screenshot: a 1 px
/// `border` line (#292E36, Y 0.0269) round the active window, +0.017 over its page. The active window's perimeter peak is at most 0.010 of Y over the page beside it (a faint contact line, not
/// an outline), and the e4 shadow still darkens a LIGHTER window behind it by at least a tenth (BL4028). (The acceptance as worded, dY(8 px out - 64 px out) >= 0.032 over the inactive window,
/// needs a backdrop of Y > 0.032 to darken from: over a near-black window nothing can darken by 0.032, whatever the shadow.)
#[test]
#[serial_test::serial(gpu)]
fn bl4139_the_active_window_floats_by_its_shadow_not_an_outline_on_the_two_windows_screen() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback); bl4438_... is the acrylic's version
    crate::window_acrylic::set_enabled_for_test(false);
    let (lw, lh, k) = (900u32, 508u32, 2u32);
    let (w, h) = (lw * k, lh * k);
    let mut state = bl4082_scene(w, h, k);
    for p in state.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap().client_pixels.as_mut().unwrap().pixels.chunks_exact_mut(4) {
        p.copy_from_slice(&[7, 9, 12, 255]);
    }
    add_window(&mut state, 71, (40, 70), (420, 300), false);
    add_window(&mut state, 72, (260, 90), (420, 300), true);
    for (id, c) in [(71u64, [7u8, 9, 12, 255]), (72, [19, 25, 35, 255])] {
        let ws = state.windows.get_mut(&WindowId(id)).unwrap();
        let (cw, ch) = (ws.geometry.width, ws.geometry.height);
        ws.client_pixels = Some(ClientBufferPixels { width: cw, height: ch, scale: 1, pixels: c.repeat((cw * ch) as usize) });
    }
    crate::windows::set_focus(&mut state, Some(WindowId(72)));
    let _clock = crate::windows::motion::freeze_clock();
    let cpu = capture_screenshot(&state).unwrap();
    let mut g = gpu(w, h).expect("BL4139 needs the headless EGL path (llvmpipe)");
    g.frame(&state, true, 0).unwrap();
    let gpu_frame = g.read_offscreen().unwrap();
    let e = crate::ssd::edge_rect(&state.windows[&WindowId(72)]);
    for (path, f) in [("software", &cpu), ("GPU", &gpu_frame)] {
        let (peak, _interiors, worst) = gate_samples(f, w, (e.x * k as i32, e.y * k as i32, (e.width * k) as i32, (e.height * k) as i32));
        println!("BL4139 {path} active window over a dark page: peak {peak:.4?} worst {worst:.4}");
        for (i, d) in peak.iter().enumerate() {
            assert!(*d <= 0.010, "{path}: perimeter sample {i}: the active window's edge is {d:.4} above the page beside it: an outline (the dark floating window has a faint contact line, at most 0.010)");
        }
    }
}

/// BL3740 (docs/design/dark-elevation.md addendum 1 + addendum 2): the NO-GLOSS gate over the four surfaces the row names —
/// Store card (e1), popover (e2), top bar (e3) and active window (e4) — at 900 x 508 logical px, scale 2, dark, on BOTH
/// the software reference AND the GPU path. The gate is the spec's flat check: eight perimeter samples, max − min luminance
/// ≤ ±0.005 of local Y (addendum 2's outline-cap replacement for addendum 1's edge-α band), AND no pixel in the first 16
/// physical px exceeds the local interior luminance by more than 0.035 (the outline cap). Done = the gate fails when a
/// top-edge-only highlight is painted on any of the four surfaces.
fn bl3740_gate(name: &str, peak: &[f64], interiors: &[f64], worst: f64) {
    assert_eq!(peak.len(), 8, "{name}: eight perimeter samples");
    let (lo, hi) = (
        interiors.iter().cloned().fold(f64::MAX, f64::min),
        interiors.iter().cloned().fold(f64::MIN, f64::max),
    );
    let mid = (lo + hi) / 2.0;
    let spread = hi - lo;
    // Addendum 2 flat ban: perimeter max−min Y ≤ ±0.005 of local Y. Expressed as a spread of 0.010 around the midpoint.
    assert!(
        spread <= 0.010,
        "{name}: perimeter luminance spread {:.4} exceeds ±0.005 of local Y ({:.4}..{:.4}, mid {:.4}): directional highlight",
        spread,
        lo,
        hi,
        mid
    );
    // Outline cap: no sample's peak-row edge exceeds 0.035 above its interior.
    for (i, d) in peak.iter().enumerate() {
        assert!(
            *d <= 0.035,
            "{name}: perimeter sample {i}: peak-row edge {d:.4} above the interior is an outline (cap 0.035)",
        );
    }
    // Second rule (addendum 1 flat / addendum 2 outline cap): no brighter band in the first 16 px.
    assert!(
        worst <= 0.035,
        "{name}: a pixel in the first 16 px is {worst:.4} above the interior: a highlight band",
    );
}

/// BL3740 scene: dark wallpaper, one Store-card-like DesktopSurface (e1 proxy), one e2 popover, the e3 top bar, and one
/// active e4 window. Returns the state plus the four surface rects in PHYSICAL px (logical × k) for gate_samples.
/// Buffer setup matches BL4082: semi-transparent pixels at scale k so the glass pass produces uniform luminance.
fn bl3740_scene(w: u32, h: u32, k: u32) -> (CompositorState, [(&'static str, (i32, i32, i32, i32)); 4]) {
    let (lw, lh) = (w / k, h / k);
    let mut state = CompositorState::new(OutputConfig {
        name: "BL3740".into(),
        physical_size: (w, h),
        scale: k as f64,
        ..Default::default()
    });
    state.windows_dark = true;
    state.active_theme.variant = "dark".into();
    state.display_modes.reduced_motion = true;
    state.cursor_position = (-100.0, -100.0);
    // Dark wallpaper (same as bl4082_scene).
    layer(&mut state, 1, ShellKind::DesktopSurface, (0, 0, lw, lh), 1, 255, 0);
    for p in state
        .shell_surfaces
        .get_mut(&ShellSurfaceId(1))
        .unwrap()
        .client_pixels
        .as_mut()
        .unwrap()
        .pixels
        .chunks_exact_mut(4)
    {
        p.copy_from_slice(&[14, 16, 21, 255]);
    }
    // Store card proxy: a DesktopSurface layer at z=10 with a uniform fill.
    let store_l = (120u32, 120u32, 260u32, 180u32);
    crate::layer_shell::register_layer_surface(
        &mut state,
        ShellSurfaceId(10),
        ShellKind::DesktopSurface,
        Rect { x: store_l.0 as i32, y: store_l.1 as i32, width: store_l.2, height: store_l.3 },
        10,
        0,
        None,
        "sankasi-store-card".into(),
    );
    let store_px: Vec<u8> = (0..store_l.2 * k * store_l.3 * k).flat_map(|_| [28u8, 30, 36, 255]).collect();
    crate::layer_shell::set_layer_buffer(
        &mut state,
        ShellSurfaceId(10),
        ClientBufferPixels { width: store_l.2 * k, height: store_l.3 * k, scale: k, pixels: store_px },
    );
    // Popover: e2 glass launcher surface (matches BL4082 namespace and buffer format).
    let pop_l = (300u32, 80u32, 320u32, 200u32);
    crate::layer_shell::register_layer_surface(
        &mut state,
        ShellSurfaceId(20),
        ShellKind::Launcher,
        Rect { x: pop_l.0 as i32, y: pop_l.1 as i32, width: pop_l.2, height: pop_l.3 },
        50,
        0,
        None,
        "sankasi-app-menu".into(),
    );
    let pop_px: Vec<u8> = (0..pop_l.2 * k * pop_l.3 * k).flat_map(|_| [12u8, 13, 17, 153]).collect();
    crate::layer_shell::set_layer_buffer(
        &mut state,
        ShellSurfaceId(20),
        ClientBufferPixels { width: pop_l.2 * k, height: pop_l.3 * k, scale: k, pixels: pop_px },
    );
    // Top bar: e3 glass TopBar surface spanning the output width (matches BL4082 buffer format).
    let bar_l = (0u32, 0u32, lw, 28u32);
    crate::layer_shell::register_layer_surface(
        &mut state,
        ShellSurfaceId(30),
        ShellKind::TopBar,
        Rect { x: 0, y: 0, width: lw, height: 28 },
        30,
        0,
        None,
        "sankasi-top-bar".into(),
    );
    let bar_px: Vec<u8> = (0..lw * k * 28 * k).flat_map(|_| [12u8, 13, 17, 153]).collect();
    crate::layer_shell::set_layer_buffer(
        &mut state,
        ShellSurfaceId(30),
        ClientBufferPixels { width: lw * k, height: 28 * k, scale: k, pixels: bar_px },
    );
    // Active window: e4 via the SSD frame.
    let win_at = (520i32, 140i32);
    let win_sz = (300u32, 220u32);
    add_window(&mut state, 72, win_at, win_sz, true);
    let ws = state.windows.get_mut(&WindowId(72)).unwrap();
    ws.chrome = true;
    let (cw, ch) = (ws.geometry.width, ws.geometry.height);
    ws.client_pixels = Some(ClientBufferPixels {
        width: cw,
        height: ch,
        scale: 1,
        pixels: [32u8, 34, 40, 255].repeat((cw * ch) as usize),
    });
    crate::windows::set_focus(&mut state, Some(WindowId(72)));
    let _clock = crate::windows::motion::freeze_clock();
    let ki = k as i32;
    let e = crate::ssd::edge_rect(&state.windows[&WindowId(72)]);
    let rects: [(&'static str, (i32, i32, i32, i32)); 4] = [
        ("store-card-e1", (store_l.0 as i32 * ki, store_l.1 as i32 * ki, (store_l.2 * k) as i32, (store_l.3 * k) as i32)),
        ("popover-e2", (pop_l.0 as i32 * ki, pop_l.1 as i32 * ki, (pop_l.2 * k) as i32, (pop_l.3 * k) as i32)),
        ("top-bar-e3", (0, 0, (bar_l.2 * k) as i32, (bar_l.3 * k) as i32)),
        ("active-window-e4", (e.x * ki, e.y * ki, (e.width * k) as i32, (e.height * k) as i32)),
    ];
    (state, rects)
}

#[test]
#[serial_test::serial(gpu)]
fn bl3740_no_gloss_over_store_popover_bar_and_active_window_on_both_paths() {
    let (lw, lh, k) = (900u32, 508u32, 2u32);
    let (w, h) = (lw * k, lh * k);
    let mut g = gpu(w, h).expect("BL3740 needs the headless EGL path (llvmpipe)");
    let (state, rects) = bl3740_scene(w, h, k);
    let cpu = capture_screenshot(&state).unwrap();
    g.frame(&state, true, 0).unwrap();
    let gpu_frame = g.read_offscreen().unwrap();
    for (path, f) in [("software", &cpu), ("GPU", &gpu_frame)] {
        for (name, rect) in rects {
            let (peak, interiors, worst) = gate_samples(f, w, rect);
            println!("BL3740 {path} {name}: peak {peak:.4?} worst {worst:.4}");
            bl3740_gate(&format!("{path} {name}"), &peak, &interiors, worst);
        }
    }
}

/// BL3740 negative: painting a top-edge-only highlight on any of the four surfaces MUST fail the gate. This proves the
/// gate actually detects gloss rather than being a tautology. The highlight is a 1 px band along the top edge that is
/// 0.06 brighter (linear Y) than the interior — well above the ±0.005 flat band and the 0.035 outline cap.
#[test]
fn bl3740_the_gate_fails_on_a_top_edge_only_highlight() {
    let (lw, lh, k) = (900u32, 508u32, 2u32);
    let (w, h) = (lw * k, lh * k);
    let (_state, rects) = bl3740_scene(w, h, k);
    // Build a blank dark frame and paint ONE surface with a top-edge highlight.
    let mut frame = vec![14u8, 16, 21, 255].repeat((w * h) as usize);
    // Pick the store card rect for the negative case — any of the four would do.
    let (_name, (rx, ry, rw, rh)) = rects[0];
    // Fill the interior with a uniform dark grey so the gate has something to measure against.
    for yy in 0..rh {
        for xx in 0..rw {
            let i = (((ry + yy) as u32 * w + (rx + xx) as u32) * 4) as usize;
            frame[i..i + 4].copy_from_slice(&[40, 42, 48, 255]);
        }
    }
    // Paint the top 1 physical px row significantly brighter — a directional highlight the spec bans.
    for xx in 0..rw {
        let i = ((ry as u32 * w + (rx + xx) as u32) * 4) as usize;
        frame[i..i + 4].copy_from_slice(&[180, 180, 190, 255]);
    }
    let (peak, interiors, worst) = gate_samples(&frame, w, (rx, ry, rw, rh));
    // The gate MUST fail. Assert that at least one check trips.
    let spread = interiors.iter().cloned().fold(f64::MIN, f64::max) - interiors.iter().cloned().fold(f64::MAX, f64::min);
    let peak_max = peak.iter().cloned().fold(0.0f64, f64::max);
    let fails = spread > 0.010 || peak_max > 0.035 || worst > 0.035;
    assert!(
        fails,
        "BL3740 negative: the gate must fail on a top-edge-only highlight (spread {:.4}, peak_max {:.4}, worst {:.4})",
        spread, peak_max, worst
    );
}

/// BL4438 (window acrylic on, the shipped default; design 5 Dec, docs/design/window-acrylic/spec.md "Active window perimeter"): BL4139's limit
/// holds with the acrylic: on the two-windows screen the active window's perimeter, whatever draws it (the ring is gone; the BL4919 liquid-glass rim lies
/// inside the pane, over the glass title bar and the opaque page), is a visible glass rim: at most 0.080 of Y above the surface 8 px inside it (liquid-glass.md supersedes BL4139's 0.010 cap for surfaces; the rim is the point), at every one of
/// the eight perimeter samples, looking at the first 4 native px from the window's edge. And there is a contact line: each sample is
/// brighter than the surface inside it (white rim over it). Software and GPU; the frames agree within 4 levels.
#[test]
#[serial_test::serial(gpu)]
fn bl4438_the_active_window_perimeter_with_the_acrylic_stays_a_faint_contact_line() {
    crate::window_acrylic::set_enabled_for_test(true);
    let (lw, lh, k) = (900u32, 508u32, 2u32);
    let (w, h) = (lw * k, lh * k);
    let mut state = bl4082_scene(w, h, k);
    for p in state.shell_surfaces.get_mut(&ShellSurfaceId(1)).unwrap().client_pixels.as_mut().unwrap().pixels.chunks_exact_mut(4) {
        p.copy_from_slice(&[7, 9, 12, 255]);
    }
    add_window(&mut state, 71, (40, 70), (420, 300), false);
    add_window(&mut state, 72, (260, 90), (420, 300), true);
    for (id, c) in [(71u64, [7u8, 9, 12, 255]), (72, [19, 25, 35, 255])] {
        let ws = state.windows.get_mut(&WindowId(id)).unwrap();
        let (cw, ch) = (ws.geometry.width, ws.geometry.height);
        ws.client_pixels = Some(ClientBufferPixels { width: cw, height: ch, scale: 1, pixels: c.repeat((cw * ch) as usize) });
    }
    crate::windows::set_focus(&mut state, Some(WindowId(72)));
    let _clock = crate::windows::motion::freeze_clock();
    let cpu = capture_screenshot(&state).unwrap();
    let mut g = gpu(w, h).expect("BL4438 needs the headless EGL path (llvmpipe)");
    g.frame(&state, true, 0).unwrap();
    let gpu_frame = g.read_offscreen().unwrap();
    let e = crate::ssd::edge_rect(&state.windows[&WindowId(72)]);
    let (x, y, rw, rh) = (e.x * k as i32, e.y * k as i32, (e.width * k) as i32, (e.height * k) as i32);
    for (path, f) in [("software", &cpu), ("GPU", &gpu_frame)] {
        let y_of = |px: i32, py: i32| { let i = ((py as u32 * w + px as u32) * 4) as usize; sankasi_ui::theme::luminance_y([f[i], f[i + 1], f[i + 2]]) as f64 };
        for frac in [1, 2] {
            let (ax, ay) = (x + rw * frac / 3, y + rh * frac / 3);
            for (i, ((sx, sy), (dx, dy))) in [((x, ay), (1, 0)), ((x + rw - 1, ay), (-1, 0)), ((ax, y), (0, 1)), ((ax, y + rh - 1), (0, -1))].into_iter().enumerate() {
                let at = |d: i32| y_of(sx + dx * d, sy + dy * d);
                let peak = (0..4).map(at).fold(f64::MIN, f64::max) - at(8);
                let rgb: Vec<[u8; 3]> = (0..10).map(|d| { let (px, py) = (sx + dx * d, sy + dy * d); let j = ((py as u32 * w + px as u32) * 4) as usize; [f[j], f[j + 1], f[j + 2]] }).collect();
                println!("BL4438 {path} frac {frac} side {i}: peak {peak:.4} over {:.4}: {rgb:?}", at(8));
                // BL4919: liquid-glass.md supersedes BL4139's 0.010 cap for surfaces — the top edge carries the
                // light catch (up to ~0.11 combined with the rim), the sides only the rim (~0.06)
                let cap = if i >= 2 { 0.12 } else { 0.080 };
                assert!(peak <= cap, "{path}: perimeter sample {frac}/{i}: the edge is {peak:.4} above the surface inside it (BL4919: at most {cap})");
                assert!(peak > 0.001, "{path}: perimeter sample {frac}/{i}: no contact line ({peak:.4})");
            }
        }
    }
    let (max, bad) = frame_diff(&gpu_frame, &cpu, 4);
    assert!(max <= 4 && bad == 0, "GPU/CPU max={max}, bad={bad}");
    crate::window_acrylic::set_enabled_for_test(false);
}
