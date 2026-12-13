//! BL1873: the acceptance gate of the 2026-11-27-2352 review's first P1 (floating surfaces show no blurred backdrop). One test
//! enumerates every surface the review names - the launcher, the calendar, notification, power, user, volume and network popovers,
//! the Alt+Tab switcher and the floating chrome (the top bar) - and, over a high-frequency stripe plate, asserts per surface that
//! (1) it resolves to a glass material, not the opaque approximation, while Reduce transparency is off, (2) the blurred backdrop is
//! measurable inside its panel: stripe contrast above zero and below the plate's own, and (3) its foreground label is untouched:
//! pixel for pixel what a no-glass (Reduce transparency) render draws.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId, WindowId};

const W: u32 = 1280;
const H: u32 = 720;
/// The plate: 100 px black/white vertical stripes.
const STRIPE: u32 = 100;
/// A client's foreground label: an opaque block this big at this offset in its buffer.
const LABEL: (u32, u32, u32, u32) = (16, 16, 48, 10);
const LABEL_INK: [u8; 4] = [244, 246, 249, 255];

/// (what the review calls it, kind, namespace, buffer size, tint alpha of its own material)
fn surfaces() -> Vec<(&'static str, ShellKind, &'static str, (u32, u32), f32)> {
    let popover = crate::shell::glass::material_num("popover", &["tint_alpha", "dark"]).unwrap() as f32;
    let chrome = crate::shell::glass::material_num("chrome", &["tint_alpha", "dark"]).unwrap() as f32;
    vec![
        ("launcher", ShellKind::Launcher, "sankasi-launcher", (420, 300), popover),
        ("calendar popover", ShellKind::Launcher, "sankasi-calendar", (360, 320), popover),
        ("notification centre", ShellKind::Launcher, "sankasi-notifications", (360, 300), popover),
        ("power popover", ShellKind::Launcher, "sankasi-battery-menu", (360, 280), popover),
        ("user popover", ShellKind::Launcher, "sankasi-user-menu", (360, 260), popover),
        ("volume popover", ShellKind::Launcher, "sankasi-volume-menu", (240, 260), popover),
        ("network popover", ShellKind::Launcher, "sankasi-wifi-menu", (360, 300), popover),
        ("floating chrome (top bar)", ShellKind::TopBar, "sankasi-top-bar", (W, 28), chrome),
    ]
}

fn plate() -> Vec<u8> {
    (0..W * H).flat_map(|i| { let v = if (i % W / STRIPE) % 2 == 0 { 255u8 } else { 0 }; [v, v, v, 255] }).collect()
}

fn scene(reduced: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL1873".into(), physical_size: (W, H), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.display_modes.reduced_transparency = reduced;
    s.cursor_position = (W as f64 - 4.0, H as f64 - 4.0);
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl1873-plate".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: plate() });
    s
}

/// The client buffer of a surface: its material's tint at `alpha` (premultiplied) with the foreground label drawn opaque on it.
fn client_pixels(size: (u32, u32), alpha: f32) -> Vec<u8> {
    let a = (alpha * 255.0).round() as u32;
    let tint = [25u32, 29, 35];
    let body = [(tint[0] * a / 255) as u8, (tint[1] * a / 255) as u8, (tint[2] * a / 255) as u8, a as u8];
    let mut px = body.repeat((size.0 * size.1) as usize);
    for y in LABEL.1..LABEL.1 + LABEL.3 {
        for x in LABEL.0..LABEL.0 + LABEL.2 {
            let i = ((y * size.0 + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&LABEL_INK);
        }
    }
    px
}

/// Place `which` so the plate's stripe edge at x = 600 runs through the middle of it (a top bar spans the width).
fn place(s: &mut CompositorState, id: u64, kind: ShellKind, ns: &str, size: (u32, u32), alpha: f32) -> Rect {
    let r = if kind == ShellKind::TopBar { Rect { x: 0, y: 0, width: size.0, height: size.1 } } else { Rect { x: 600 - size.0 as i32 / 2, y: 200, width: size.0, height: size.1 } };
    crate::layer_shell::register_layer_surface(s, ShellSurfaceId(id), kind, r, if kind == ShellKind::TopBar { 20 } else { 50 }, if kind == ShellKind::TopBar { 28 } else { 0 }, None, ns.into());
    crate::layer_shell::set_layer_buffer(s, ShellSurfaceId(id), ClientBufferPixels { width: size.0, height: size.1, scale: 1, pixels: client_pixels(size, alpha) });
    r
}

fn luma(f: &[u8], x: u32, y: u32) -> f64 {
    let i = ((y * W + x) * 4) as usize;
    0.2126 * f[i] as f64 + 0.7152 * f[i + 1] as f64 + 0.0722 * f[i + 2] as f64
}

/// Population standard deviation of luminance over `r` (clear of the label and the panel's edge), and the plate's over the same area.
fn spread(f: &[u8], r: Rect) -> f64 {
    let mut v = Vec::new();
    // inset from the panel edge (a thin bar only a little), and clear of the label
    let (top, bottom) = if r.height < 60 { (4, 4) } else { (30, 6) };
    for y in (r.y as u32 + top)..(r.y as u32 + r.height - bottom) {
        for x in (r.x as u32 + 70)..(r.x as u32 + r.width - 8) {
            v.push(luma(f, x, y));
        }
    }
    let m = v.iter().sum::<f64>() / v.len() as f64;
    (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
}

fn label_pixels(f: &[u8], r: Rect) -> Vec<[u8; 3]> {
    let mut v = Vec::new();
    for y in LABEL.1..LABEL.1 + LABEL.3 {
        for x in LABEL.0..LABEL.0 + LABEL.2 {
            let i = (((r.y as u32 + y) * W + r.x as u32 + x) * 4) as usize;
            v.push([f[i], f[i + 1], f[i + 2]]);
        }
    }
    v
}

#[test]
fn bl1873_every_floating_surface_the_review_names_shows_blurred_backdrop_detail_and_keeps_its_label_sharp() {
    let plate_spread = {
        let s = scene(false);
        let f = capture_screenshot(&s).unwrap();
        spread(&f, Rect { x: 420, y: 200, width: 360, height: 300 })
    };
    assert!(plate_spread > 100.0, "the plate is high contrast: {plate_spread}");
    for (name, kind, ns, size, alpha) in surfaces() {
        // 1. a glass material, not the opaque approximation, with Reduce transparency off
        assert!(glass::is_glass(kind), "{name}: its shell kind must be glass");
        if kind != ShellKind::TopBar {
            assert!(glass::bar_material(kind, ns), "{name}: its namespace {ns} must take the shell's glass material");
        }
        assert!(alpha < 0.92, "{name}: tint alpha {alpha} leaves room for the backdrop");
        let mut glass_scene = scene(false);
        let r = place(&mut glass_scene, 10, kind, ns, size, alpha);
        assert!(glass::has_translucency(&client_pixels(size, alpha)), "{name}: a translucent client");
        let mut flat_scene = scene(true);
        // under Reduce transparency the shell paints its materials opaque (tint alpha 1.0), as `popover_tint_alpha(.., true)` does
        place(&mut flat_scene, 10, kind, ns, size, 1.0);
        let (with, without) = (capture_screenshot(&glass_scene).unwrap(), capture_screenshot(&flat_scene).unwrap());
        // 2. the blurred backdrop is measurable inside the panel: some, but far less than the plate
        let (inside, bare) = (spread(&with, r), spread(&without, r));
        assert!(inside > 0.0, "{name}: no backdrop detail inside the panel (spread {inside:.3})");
        assert!(inside < plate_spread, "{name}: the backdrop is blurred, not the raw plate ({inside:.1} vs {plate_spread:.1})");
        assert!(inside > bare, "{name}: glass shows the backdrop where the no-glass render does not ({inside:.2} vs {bare:.2})");
        // 3. the foreground label is exactly what the no-glass render draws
        assert_eq!(label_pixels(&with, r), label_pixels(&without, r), "{name}: glyph pixels must not change under glass");
        assert!(label_pixels(&with, r).iter().all(|p| *p == [LABEL_INK[0], LABEL_INK[1], LABEL_INK[2]]), "{name}: the label stays fully opaque");
    }
}

#[test]
fn bl1873_the_alt_tab_switcher_shows_blurred_backdrop_detail_and_a_sharp_title() {
    let open = |reduced: bool| {
        let mut s = scene(reduced);
        for id in 1..=2 {
            crate::windows::add_window(&mut s, WindowId(id), format!("Files {id}"), Rect { x: 40, y: 80, width: 300, height: 200 }, "org.sankasi.files".into());
        }
        crate::windows::switcher_step(&mut s, false, false);
        s
    };
    let glass_scene = open(false);
    let (glass_frame, flat_frame) = (capture_screenshot(&glass_scene).unwrap(), capture_screenshot(&open(true)).unwrap());
    // BL9029: the panel is the open switcher's own (tile widths follow each window's aspect), not the uniform base-size row of `layout`
    let (panel, _, _) = switcher::layout_state(&glass_scene, glass_scene.switcher.as_ref().unwrap(), W, H);
    // the band above the cards: frosted stripes, far less than the plate's, more than the opaque sheet's
    let band = Rect { x: panel.x, y: panel.y, width: panel.width, height: 22 };
    let (inside, bare) = (spread(&glass_frame, band), spread(&flat_frame, band));
    assert!(inside > bare && inside > 0.0, "switcher: backdrop detail measurable inside the sheet ({inside:.2} vs opaque {bare:.2})");
    assert!(inside < 100.0, "switcher: blurred, not the raw plate ({inside:.1})");
    // title glyphs: the same ink in both renders (pixels near the foreground colour keep their count)
    let ink = |f: &[u8]| (panel.y as u32..(panel.y + panel.height as i32) as u32).flat_map(|y| (panel.x as u32..panel.x as u32 + panel.width).map(move |x| (x, y))).filter(|&(x, y)| luma(f, x, y) > 225.0).count();
    let (a, b) = (ink(&glass_frame) as f64, ink(&flat_frame) as f64);
    assert!(a > 0.0 && (a - b).abs() / b.max(1.0) < 0.25, "switcher: title ink {a} vs {b} must match between glass and no-glass");
}
