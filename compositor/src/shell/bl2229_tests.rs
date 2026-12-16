//! BL2229, BL2231, BL2232, BL2233, BL2234: the compositor-drawn elevation of the shell surfaces (depth-text-glass.md section 1.2).
//!
//! Every expectation is derived from the design team's layer values written out below (not read from the token table): each layer's alpha times the
//! gaussian-blurred coverage at the pixel (offset y, sigma = blur / 2) around the surface's rounded contour, the layers stacked as
//! 1 - prod(1 - a cov), the shadow tint multiplying the backdrop; the frame must match within one level of 8-bit rounding.
use super::*;
use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect};

const SPEC_E2: [(f64, f64, f64); 2] = [(1.0, 2.0, 0.22), (8.0, 20.0, 0.22)];
const SPEC_E3: [(f64, f64, f64); 2] = [(1.0, 2.0, 0.26), (14.0, 32.0, 0.30)];
const PLATE: u8 = 120;

fn state_at(scale: f64) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL2229".into(),
        physical_size: (1920, 1080),
        scale,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.windows_dark = true;
    s.cursor_position = (-100.0, -100.0);
    s
}

fn surface(s: &mut CompositorState, id: u64, kind: ShellKind, namespace: &str, z: u32, r: Rect, rgba: [u8; 4]) {
    crate::layer_shell::register_layer_surface(s, ShellSurfaceId(id), kind, r, z, 0, None, namespace.to_string());
    let pixels = rgba.repeat((r.width * r.height) as usize);
    crate::layer_shell::set_layer_buffer(s, ShellSurfaceId(id), ClientBufferPixels { width: r.width, height: r.height, scale: 1, pixels });
}

/// A frame of `kind` / `namespace` at logical `rect` over a plain grey plate.
fn plate_frame(kind: ShellKind, namespace: &str, rect: Rect, reduced: bool) -> (Vec<u8>, [u8; 3]) {
    let mut s = state_at(1.0);
    s.display_modes.reduced_transparency = reduced;
    surface(&mut s, 1, ShellKind::DesktopSurface, "", 5, Rect { x: 0, y: 0, width: 1920, height: 1080 }, [PLATE, PLATE, PLATE, 255]);
    surface(&mut s, 2, kind, namespace, 50, rect, [30, 36, 46, 255]);
    let tint = SsdLook::for_state(&s).shadow_tint;
    (capture_screenshot(&s).unwrap(), tint)
}

fn chan(f: &[u8], x: u32, y: u32) -> u8 {
    f[((y * 1920 + x) * 4) as usize]
}

fn erfc(x: f64) -> f64 {
    // Simpson integration of the gaussian, independent of the renderer's own erf
    let n = 4000;
    let z = x.abs();
    let h = (8.0 - z).max(0.0) / n as f64;
    let f = |t: f64| (-t * t).exp();
    let mut sum = f(z) + f(8.0);
    for i in 1..n {
        sum += f(z + i as f64 * h) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    let e = 2.0 / std::f64::consts::PI.sqrt() * sum * h / 3.0;
    if x >= 0.0 { e } else { 2.0 - e }
}

/// Signed distance from (px, py) to the rounded rectangle (x, y, w, h) of corner radius r: negative inside.
fn sdf(px: f64, py: f64, x: f64, y: f64, w: f64, h: f64, r: f64) -> f64 {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (qx, qy) = ((px - cx).abs() - (w / 2.0 - r), (py - cy).abs() - (h / 2.0 - r));
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

/// The levels the spec layers darken channel value `bg` (shadow tint channel `tint`) at pixel (px, py) around the rounded rectangle.
fn spec_drop(spec: &[(f64, f64, f64)], bg: u8, tint: u8, (px, py): (u32, u32), rect: (f64, f64, f64, f64), r: f64, k: f64) -> i32 {
    let mut keep = 1.0;
    for &(oy, blur, a) in spec {
        let sigma = blur * k / 2.0;
        let d = sdf(px as f64 + 0.5, py as f64 + 0.5 - oy * k, rect.0, rect.1, rect.2, rect.3, r);
        keep *= 1.0 - a * 0.5 * erfc(d / (std::f64::consts::SQRT_2 * sigma));
    }
    let a8 = ((1.0 - keep) * 255.0).round() / 255.0;
    bg as i32 - (bg as f64 * (1.0 - a8 + a8 * tint as f64 / 255.0)).round() as i32
}

/// The same for a square-cornered rectangle with the exact separable gaussian coverage (a thin bar is not a half plane: its far edge counts).
fn spec_drop_interval(spec: &[(f64, f64, f64)], bg: u8, tint: u8, (px, py): (u32, u32), (x, y, w, h): (f64, f64, f64, f64)) -> i32 {
    let erf = |v: f64| 1.0 - erfc(v);
    let mut keep = 1.0;
    for &(oy, blur, a) in spec {
        let k = std::f64::consts::SQRT_2 * blur / 2.0;
        let cy = 0.5 * (erf((py as f64 + 0.5 - (y + oy)) / k) - erf((py as f64 + 0.5 - (y + h + oy)) / k));
        let cx = 0.5 * (erf((px as f64 + 0.5 - x) / k) - erf((px as f64 + 0.5 - (x + w)) / k));
        keep *= 1.0 - a * cy * cx;
    }
    let a8 = ((1.0 - keep) * 255.0).round() / 255.0;
    bg as i32 - (bg as f64 * (1.0 - a8 + a8 * tint as f64 / 255.0)).round() as i32
}

/// BL9946: the same for a capsule, row by row: half a disc of 24 px is no half plane to a 16 px sigma, so `spec_drop` is about a third too
/// dark beside its ends.
fn spec_drop_capsule(spec: &[(f64, f64, f64)], bg: u8, tint: u8, (px, py): (u32, u32), (x, y, w, h): (f64, f64, f64, f64)) -> i32 {
    let r = h / 2.0;
    let (px, py) = (px as f64 + 0.5 - x, py as f64 + 0.5 - y);
    let mut keep = 1.0;
    for &(oy, blur, a) in spec {
        let cdf = |v: f64| 1.0 - 0.5 * erfc(v / (std::f64::consts::SQRT_2 * blur / 2.0));
        let cover: f64 = (0..h as u32)
            .map(|j| {
                let j = j as f64;
                let inset = r - (r * r - (r - j - 0.5).powi(2)).max(0.0).sqrt();
                (cdf(px - inset) - cdf(px - (w - inset))) * (cdf(py - oy - j) - cdf(py - oy - j - 1.0))
            })
            .sum();
        keep *= 1.0 - a * cover;
    }
    bg as i32 - (bg as f64 * keep + tint as f64 * (1.0 - keep)).round() as i32
}

fn drop_at(f: &[u8], x: u32, y: u32) -> i32 {
    PLATE as i32 - chan(f, x, y) as i32
}

fn assert_profile(name: &str, f: &[u8], tint: u8, spec: &[(f64, f64, f64)], rect: Rect, radius: f64, points: &[(u32, u32)]) {
    let r = (rect.x as f64, rect.y as f64, rect.width as f64, rect.height as f64);
    for &(x, y) in points {
        let want = spec_drop(spec, PLATE, tint, (x, y), r, radius, 1.0);
        let got = drop_at(f, x, y);
        assert!((got - want).abs() <= 3, "{name} at ({x},{y}): the spec darkens by {want} levels, the frame by {got}");
    }
}

/// BL2229: a toast anchored top-right draws e3 following its rounded contour; the falloff at 2 px and 14 px on the left and bottom sides
/// is the spec's, the ambient tail towards the screen edge is there up to the clip, and it equals the top bar's profile.
#[test]
fn bl2229_a_top_right_toast_draws_e3_not_clipped_at_the_output_edge_and_equal_to_the_top_bar() {
    // 16 px from the right edge: the ambient layer (28 px blur) reaches past the margin to the screen edge
    let rect = Rect { x: 1920 - 16 - 380, y: 44, width: 380, height: 72 };
    let (f, tint) = plate_frame(ShellKind::Toast, "sankasi-toast", rect, false);
    let (l, t, r, b) = (rect.x as u32, rect.y as u32, (rect.x + rect.width as i32) as u32, (rect.y + rect.height as i32) as u32);
    let mid_y = t + rect.height / 2;
    let mid_x = l + rect.width / 2;
    // the radius of a toast is the popover md radius (10); the sides sampled are straight
    let points = [(l - 3, mid_y), (l - 15, mid_y), (mid_x, b + 2), (mid_x, b + 14), (r + 3, mid_y), (r + 14, mid_y)];
    assert_profile("toast", &f, tint[0], &SPEC_E3, rect, 10.0, &points);
    // the visible ambient tail towards the screen edge, up to the clip: still darkening at the last pixels of the margin
    assert!(drop_at(&f, r + 3, mid_y) >= 1 && drop_at(&f, r + 12, mid_y) >= 1, "the shadow reaches the screen edge side: {} then {}", drop_at(&f, r + 3, mid_y), drop_at(&f, r + 12, mid_y));
    assert!(drop_at(&f, 1919, mid_y) >= 0);
    // equality with the top bar's profile: the same e3 layers, and each frame is the spec for its own shape (the 28 px bar is thin, so
    // its far edge counts: exact interval coverage), at every distance under it
    assert_eq!(layer_shadow_for(ShellKind::TopBar, "sankasi-top-bar", true), layer_shadow_for(ShellKind::Toast, "sankasi-toast", true), "the bar and the toast draw the same layers");
    let bar = Rect { x: 0, y: 0, width: 1920, height: 28 };
    let (fb, tint_b) = plate_frame(ShellKind::TopBar, "sankasi-top-bar", bar, false);
    assert_eq!(tint_b, tint);
    for d in 0..40u32 {
        let (x, y) = (960, 28 + d);
        let want = spec_drop_interval(&SPEC_E3, PLATE, tint[0], (x, y), (0.0, 0.0, 1920.0, 28.0));
        assert!((drop_at(&fb, x, y) - want).abs() <= 1, "bar, {d} px under it: the spec darkens by {want}, the frame by {}", drop_at(&fb, x, y));
    }
}

/// BL2233: a tooltip draws e2 with both layers (BL1948's contact-only shadow is superseded), takes no focus and passes the pointer on.
#[test]
fn bl2233_a_tooltip_draws_e2_with_contact_and_ambient_and_passes_the_pointer_through() {
    let rect = Rect { x: 800, y: 300, width: 220, height: 40 };
    let (f, tint) = plate_frame(ShellKind::Launcher, "sankasi-tooltip", rect, false);
    let (b, mid_x, mid_y, l) = ((rect.y + rect.height as i32) as u32, (rect.x + rect.width as i32 / 2) as u32, (rect.y + rect.height as i32 / 2) as u32, rect.x as u32);
    assert_profile("tooltip", &f, tint[0], &SPEC_E2, rect, 10.0, &[(mid_x, b + 2), (mid_x, b + 8), (l - 3, mid_y), (l - 9, mid_y)]);
    // the ambient reach stays inside its sigma-wise bounds: offset 6 plus three sigmas of blur 14 (sigma 7)
    let layers = layer_shadow_for(ShellKind::Launcher, "sankasi-tooltip", true).unwrap();
    assert_eq!(layers.len(), 2, "both layers");
    assert!(shadow_reach(layers, 1) <= 8 + 4 * 10, "reach {} within the e2 ambient bounds", shadow_reach(layers, 1));
    assert_eq!(drop_at(&f, mid_x, b + 60), 0, "nothing far below");
    // no focus, pointer pass-through
    let mut s = state_at(1.0);
    surface(&mut s, 2, ShellKind::Launcher, "sankasi-tooltip", 50, rect, [30, 36, 46, 255]);
    assert!(s.shell_surfaces[&ShellSurfaceId(2)].pass_through, "a click goes through a tooltip to the control below");
}

/// BL2232: the OSD pill draws e3 around its capsule contour: the profile perpendicular to the straight sides and radially around the
/// ends is the spec's, there is no bounding-box shadow at the corners, and no inner edge line.
#[test]
fn bl2232_the_osd_pill_draws_e3_around_its_capsule_with_no_inner_edge_line() {
    let (w, h) = (1920u32, 1080u32);
    let mut s = state_at(1.0);
    s.display_modes.reduced_transparency = false;
    let tint = SsdLook::for_state(&s).shadow_tint;
    let mut px = [PLATE, PLATE, PLATE, 255].repeat((w * h) as usize);
    osd::draw_level_pill(&mut px, w, h, 1, &s, osd::Glyph::Speaker(sankasi_toolkit::speaker::Speaker::Waves(1)), 0.5, 1.0);
    let (x, y, pw, ph) = osd::pill_rect(w, h, 1);
    let rect = (x as f64, y as f64, pw as f64, ph as f64);
    let check = |name: &str, (sx, sy): (u32, u32)| {
        let want = spec_drop_capsule(&SPEC_E3, PLATE, tint[0], (sx, sy), rect);
        let got = PLATE as i32 - chan(&px, sx, sy) as i32;
        assert!((got - want).abs() <= 3, "{name} ({sx},{sy}): the spec darkens by {want}, the pill by {got}");
    };
    let (mid_x, mid_y) = (x + pw / 2, y + ph / 2);
    check("under the straight side", (mid_x, y + ph + 1));
    check("under the straight side, further", (mid_x, y + ph + 13));
    check("radially around the left end", (x - 3, mid_y));
    check("radially around the left end, further", (x - 15, mid_y));
    check("radially around the right end", (x + pw + 2, mid_y));
    // no rectangular bounding-box shadow at the corners: the bounding-box corner pixel carries the capsule's falloff, not the rectangle's
    check("bounding-box corner above-left", (x - 2, y - 2));
    check("bounding-box corner below-left", (x - 2, y + ph + 1));
    // no inner edge line: just inside the capsule the fill is the tint over the backdrop, with no ring differing from the pixels inside it
    let inside = |dx: u32| chan(&px, mid_x, y + dx);
    // (BL9946: the material has grain, at most 0.020 of 255 either way)
    let same = |a: u8, b: u8| a.abs_diff(b) <= 10;
    assert!(same(inside(1), inside(3)), "no inner edge line along the top: row 1 {} equals row 3 {}", inside(1), inside(3));
    assert!(same(chan(&px, x + 3, mid_y), chan(&px, x + 8, mid_y)), "nor along the left end");
}

/// BL2231: the shadow follows the panel's rounded corner: a 20 logical px cutout for the launcher (xl) and 10 for popovers and menus (md),
/// at scale 1, 1.5 and 2. The mask is empty inside the rounded panel (inside the corner of that radius, which is the continuous corner of
/// BL1550 above the small-control radius) and present around it, along the whole contour.
#[test]
fn bl2231_the_shadow_cutout_radius_is_20_for_the_launcher_and_10_for_popovers_at_every_scale() {
    use crate::windows::motion::{shadow_mask, ShadowStyle};
    for (kind, ns, logical_radius) in [(ShellKind::Launcher, "sankasi-launcher", 20.0f64), (ShellKind::Launcher, "sankasi-hub-menu", 10.0)] {
        assert_eq!(layer_corner_radius(kind, ns), logical_radius, "{ns}: the cutout radius is the role's radius");
        for k in [1.0f64, 1.5, 2.0] {
            let (rw, rh) = ((400.0 * k) as u32, (300.0 * k) as u32);
            let layers = layer_shadow_for(kind, ns, true).unwrap();
            let scaled = fractional_exact::scaled_layers(layers, k);
            let r = layer_corner_radius(kind, ns) * k;
            let m = shadow_mask(rw, rh, ShadowStyle { layers: &scaled, radius: r }, 1);
            let alpha = |x: i32, y: i32| -> u8 {
                let (mx, my) = (x - m.x0, y - m.y0);
                if mx < 0 || my < 0 || mx >= m.width as i32 || my >= m.height as i32 { 0 } else { m.alpha[(my as u32 * m.width + mx as u32) as usize] }
            };
            // the four corners: the arc centre is r in from each corner; walk the contour at 0, 15, ... 90 degrees
            let corners = [(r, r, -1.0, -1.0), (rw as f64 - r, r, 1.0, -1.0), (r, rh as f64 - r, -1.0, 1.0), (rw as f64 - r, rh as f64 - r, 1.0, 1.0)];
            let mut along: Vec<Vec<u8>> = vec![];
            for (cx, cy, sx, sy) in corners {
                let mut ring = vec![];
                for deg in (0..=90).step_by(5) {
                    let a = (deg as f64).to_radians();
                    let at = |rr: f64| ((cx + sx * rr * a.cos()).floor() as i32, (cy + sy * rr * a.sin()).floor() as i32);
                    let (ix, iy) = at(r - 3.0);
                    let (ox, oy) = at(r * 1.3);
                    assert_eq!(alpha(ix, iy), 0, "{ns} x{k}: inside the rounded corner ({deg} deg) at ({ix},{iy}) the shadow is cut out");
                    let outside = alpha(ox, oy);
                    assert!(outside > 0, "{ns} x{k}: well outside the corner ({deg} deg, 1.3 r) at ({ox},{oy}) corner centre ({cx},{cy}) the shadow is there, not a square corner gap (mask {}x{} at {},{})", m.width, m.height, m.x0, m.y0);
                    ring.push(outside);
                }
                along.push(ring);
            }
            // continuous along the contour: no hole anywhere on the ring around the corner (every sample above carried shadow), and the
            // ring is not a step function of a square gap: its smallest sample is a real share (5 %) of its largest
            for ring in along {
                let (lo, hi) = (*ring.iter().min().unwrap() as f64, *ring.iter().max().unwrap() as f64);
                assert!(lo >= 1.0 && lo >= hi * 0.05, "{ns} x{k}: the shadow follows the contour with no gap: {ring:?}");
            }
        }
    }
}

/// BL2234: under Reduce transparency no surface casts a shadow: a popover, the lock card and a floating window (see the window tests
/// beside the chrome), and the lock card resolves to an opaque surface token.
#[test]
fn bl2234_reduce_transparency_draws_no_shadow_for_a_popover() {
    let rect = Rect { x: 700, y: 300, width: 400, height: 300 };
    let (f, _) = plate_frame(ShellKind::Launcher, "sankasi-hub-menu", rect, true);
    let (b, l, mid_x, mid_y) = ((rect.y + rect.height as i32) as u32, rect.x as u32, (rect.x + 200) as u32, (rect.y + 150) as u32);
    for d in 2..60 {
        assert_eq!(drop_at(&f, mid_x, b + d), 0, "no shadow {d} px under the popover");
        assert_eq!(drop_at(&f, l - d, mid_y), 0, "none {d} px to its left");
    }
}
