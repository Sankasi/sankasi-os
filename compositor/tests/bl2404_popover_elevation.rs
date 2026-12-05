//! BL2404 (compositor/elevation, P1): Popover ambient shadow uses two-layer elevation per
//! depth-text-glass.md §1.1 / §1.2: e2 (menus, popovers, tooltips) is contact y=1 blur=2 α=0.36 dark / 0.22 light and ambient y=6 blur=14 α=0.26 dark / 0.18 light.
//! (BL2404 first applied the Settings e4 dark override of depth-text-glass-rev1 §4.1 to e2: a mis-citation, reverted; §4.1 is not an e2 spec.)
//! Test verifies the design tokens have the correct e2 values and that the rendered shadow
//! luminance profile at 8 px and 24 px offsets from a popover perimeter matches the spec.

use sankasi_compositor::windows::motion::{draw_shadow, FRect, ShadowStyle};

/// Luminance of an RGBA pixel (0..255).
fn luma(rgba: &[u8]) -> f64 {
    0.2126 * rgba[0] as f64 + 0.7152 * rgba[1] as f64 + 0.0722 * rgba[2] as f64
}

/// Read e2 elevation layers from design/tokens.json.
fn e2_layers(dark: bool) -> Vec<(f64, f64, f64)> {
    let tokens: serde_json::Value = serde_json::from_str(
        include_str!("../../design/tokens.json"),
    )
    .expect("tokens.json must parse");
    let alpha_key = if dark { "a" } else { "a_light" };
    tokens["elevation"]["levels"]["2"]
        .as_array()
        .expect("e2 must exist")
        .iter()
        .map(|l| {
            (
                l["y"].as_f64().unwrap(),
                l["blur"].as_f64().unwrap(),
                l[alpha_key].as_f64().unwrap(),
            )
        })
        .collect()
}

/// Render a shadow-only frame with given e2 layers over a mid-tone background.
fn render_e2_shadow(w: u32, h: u32, rect: FRect, radius: f64, dark: bool) -> Vec<u8> {
    let bg: [u8; 4] = if dark { [40, 40, 40, 255] } else { [180, 180, 180, 255] };
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    for chunk in pixels.chunks_exact_mut(4) {
        chunk.copy_from_slice(&bg);
    }
    let layers = e2_layers(dark);
    draw_shadow(
        &mut pixels,
        w,
        h,
        rect,
        ShadowStyle { layers: &layers, radius },
        [0, 0, 0],
        1,
        1.0,
    );
    pixels
}

/// Sample mean luminance along one edge at `offset` px outside the perimeter.
fn sample_edge_luma(pixels: &[u8], w: u32, h: u32, rect: FRect, offset: i32, edge: u8, sample_len: u32) -> f64 {
    let mut sum = 0.0;
    let mut n = 0u32;
    let rx = rect.x as i32;
    let ry = rect.y as i32;
    let rw = rect.w as i32;
    let rh = rect.h as i32;
    for i in 0..sample_len {
        let (px, py) = match edge {
            0 => (rx + i as i32, ry - offset),
            1 => (rx + rw + offset - 1, ry + i as i32),
            2 => (rx + i as i32, ry + rh + offset - 1),
            _ => (rx - offset, ry + i as i32),
        };
        if px >= 0 && py >= 0 && (px as u32) < w && (py as u32) < h {
            let idx = ((py as u32 * w + px as u32) * 4) as usize;
            sum += luma(&pixels[idx..idx + 4]);
            n += 1;
        }
    }
    if n > 0 { sum / n as f64 } else { 0.0 }
}

#[test]
fn bl2404_e2_tokens_match_the_canonical_two_layer_values() {
    // depth-text-glass.md 1.1: dark contact y=1 blur=2 α=0.36, ambient y=6 blur=14 α=0.26
    let dark = e2_layers(true);
    assert_eq!(dark.len(), 2, "e2 must have exactly 2 layers");
    assert_eq!((dark[0].0, dark[0].1), (1.0, 2.0), "e2 contact y/blur");
    assert!((dark[0].2 - 0.36).abs() < 0.001, "e2 contact α dark={}", dark[0].2);
    assert_eq!((dark[1].0, dark[1].1), (6.0, 14.0), "e2 ambient y/blur");
    assert!((dark[1].2 - 0.26).abs() < 0.001, "e2 ambient α dark={}", dark[1].2);

    // light: contact α=0.22, ambient α=0.18, and lighter than the dark look at both layers
    let light = e2_layers(false);
    assert_eq!(light.len(), 2);
    assert_eq!((light[0].0, light[0].1, light[1].0, light[1].1), (1.0, 2.0, 6.0, 14.0));
    assert!((light[0].2 - 0.22).abs() < 0.001, "e2 contact α light={}", light[0].2);
    assert!((light[1].2 - 0.18).abs() < 0.001, "e2 ambient α light={}", light[1].2);
    assert!(light[0].2 < dark[0].2 && light[1].2 < dark[1].2, "the light look is lighter than the dark one at every layer");
}

#[test]
fn bl2404_popover_shadow_profile_has_a_contact_zone_and_a_softer_ambient_zone() {
    let (w, h) = (600u32, 400u32);
    let rect = FRect { x: 200.0, y: 150.0, w: 200.0, h: 100.0 };
    for dark in [true, false] {
        let pixels = render_e2_shadow(w, h, rect, 10.0, dark);
        let at = |o| sample_edge_luma(&pixels, w, h, rect, o, 2, 100);
        let (l2, l8, l14, bg) = (at(2), at(8), at(14), at(80));
        // contact: a clear darkening right at the edge; ambient: still darker than the open backdrop 8 px out (blur 14 reaches ~14 px below the 6 px offset)
        assert!(l2 < bg - 3.0, "dark={dark}: the contact zone darkens at 2 px (l2={l2:.1}, bg={bg:.1})");
        assert!(l8 < bg - 0.5, "dark={dark}: the ambient zone still darkens at 8 px (l8={l8:.1}, bg={bg:.1})");
        // falling off monotonically with distance, nearer is darker
        assert!(l2 <= l8 + 0.01 && l8 <= l14 + 0.01 && l14 <= bg + 0.01, "dark={dark}: the shadow falls off with distance: {l2:.1} {l8:.1} {l14:.1} {bg:.1}");
    }
}

#[test]
fn bl2404_two_layer_elevation_produces_nonuniform_gradient() {
    // the contact layer (blur 2) and the ambient layer (blur 14) give a profile that falls fast near the edge and slowly beyond it
    let (w, h) = (600u32, 400u32);
    let rect = FRect { x: 200.0, y: 150.0, w: 200.0, h: 100.0 };
    let pixels = render_e2_shadow(w, h, rect, 10.0, true);
    let at = |o| sample_edge_luma(&pixels, w, h, rect, o, 2, 100);
    let (l1, l4, l12, l24) = (at(1), at(4), at(12), at(24));
    let near_rate = (l4 - l1).abs() / 3.0;
    let far_rate = (l24 - l12).abs() / 12.0;
    assert!(l24 - l1 > 3.0, "a measurable gradient across the shadow (l1={l1:.1}, l24={l24:.1})");
    assert!(near_rate > far_rate * 1.5, "the contact zone falls faster than the ambient tail: near {near_rate:.3}/px, far {far_rate:.3}/px");
}
