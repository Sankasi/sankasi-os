//! BL1944: Power, User, Volume and Network popover elevation — all four draw e2 contact and ambient layers regardless of their
//! small size, with the ambient radius scaled by the token not by panel area. Pixel tests assert the same falloff profile at
//! 6 px and 16 px within tolerance, so the small Volume panel is not under-shadowed.
use super::*;
use crate::windows::motion::{draw_shadow, FRect, ShadowStyle};

/// The four bar popovers from review 2026-11-28-0017: (name, namespace, width, height).
fn popovers() -> Vec<(&'static str, &'static str, u32, u32)> {
    vec![
        ("power", "sankasi-battery-menu", 360, 280),
        ("user", "sankasi-user-menu", 360, 260),
        ("volume", "sankasi-volume-menu", 240, 260),
        ("network", "sankasi-wifi-menu", 360, 300),
    ]
}

/// Render an e2 shadow for a panel of the given size into a buffer large enough to capture the full shadow extent.
/// Returns (pixels, width, height, panel_rect).
fn render_e2_shadow(w: u32, h: u32) -> (Vec<u8>, u32, u32, FRect) {
    let layers = elevation_layers_for(2, true);
    let style = ShadowStyle {
        layers,
        radius: 6.0, // standard popover corner radius
    };
    // Shadow extent: ambient layer has blur=12, so shadow extends ~36px beyond panel
    let pad: u32 = 48;
    let buf_w = w + 2 * pad;
    let buf_h = h + 2 * pad;
    let mut pixels = vec![255u8; (buf_w * buf_h * 4) as usize]; // white background
    let r = FRect {
        x: pad as f64,
        y: pad as f64,
        w: w as f64,
        h: h as f64,
    };
    draw_shadow(
        &mut pixels,
        buf_w,
        buf_h,
        r,
        style,
        [0, 0, 0], // black shadow tint
        1,           // scale
        1.0,         // full strength
    );
    (pixels, buf_w, buf_h, r)
}

/// Sample the shadow alpha at a given offset from the panel edge (outside the panel).
/// Returns the average alpha in a band `offset` pixels outside the bottom edge, centred horizontally.
fn shadow_alpha_at_offset(pixels: &[u8], buf_w: u32, buf_h: u32, panel: FRect, offset: i32) -> f64 {
    let y = (panel.y as i32 + panel.h as i32 + offset) as u32;
    if y >= buf_h {
        return 0.0;
    }
    // Sample a horizontal band centred on the panel, avoiding edges
    let margin = 20u32;
    let x_start = panel.x as u32 + margin;
    let x_end = (panel.x as u32 + panel.w as u32).saturating_sub(margin);
    if x_start >= x_end {
        return 0.0;
    }
    let mut sum = 0.0f64;
    let mut count = 0u32;
    for x in x_start..x_end {
        // Alpha is encoded as darkness on white background: shadow makes pixels darker
        // Convert to effective alpha: alpha = 1.0 - (luma / 255.0)
        let i = ((y * buf_w + x) * 4) as usize;
        let luma = 0.2126 * pixels[i] as f64 + 0.7152 * pixels[i + 1] as f64 + 0.0722 * pixels[i + 2] as f64;
        sum += (255.0 - luma) / 255.0;
        count += 1;
    }
    if count == 0 {
        0.0
    } else {
        sum / count as f64
    }
}

/// BL1944: all four popovers produce the same e2 falloff profile at 6 px and 16 px
/// from the panel edge, within tolerance. The small Volume panel must not be
/// under-shadowed relative to larger popovers.
#[test]
fn bl1944_all_popovers_share_e2_falloff_at_6_and_16_px() {
    let offsets = [6i32, 16];
    // Tolerance: shadow alpha values may differ slightly due to panel size affecting
    // corner coverage, but must be within 15% relative or 0.02 absolute.
    let rel_tol = 0.15;
    let abs_tol = 0.02;

    // Collect alpha profiles for each popover at each offset
    let mut profiles: Vec<(&str, [f64; 2])> = Vec::new();
    for (name, _ns, w, h) in popovers() {
        let (pixels, buf_w, buf_h, panel) = render_e2_shadow(w, h);
        let mut alphas = [0.0f64; 2];
        for (i, &offset) in offsets.iter().enumerate() {
            alphas[i] = shadow_alpha_at_offset(&pixels, buf_w, buf_h, panel, offset);
        }
        profiles.push((name, alphas));
    }

    // Assert all popovers match the first (power) within tolerance at each offset
    let reference = profiles[0].1;
    for (name, alphas) in &profiles[1..] {
        for (i, &offset) in offsets.iter().enumerate() {
            let ref_a = reference[i];
            let got_a = alphas[i];
            let diff = (ref_a - got_a).abs();
            let rel_diff = if ref_a > 0.001 {
                diff / ref_a
            } else {
                diff
            };
            assert!(
                diff <= abs_tol || rel_diff <= rel_tol,
                "BL1944: {} shadow at {}px differs from reference: got {:.4}, ref {:.4} \
                 (abs diff {:.4}, rel diff {:.4}; tolerances: abs={}, rel={})",
                name,
                offset,
                got_a,
                ref_a,
                diff,
                rel_diff,
                abs_tol,
                rel_tol
            );
        }
    }

    // Additionally assert that the Volume popover (smallest) has non-trivial shadow
    // at both offsets — it must not be under-shadowed.
    let volume = profiles.iter().find(|(n, _)| *n == "volume").unwrap();
    for (i, &offset) in offsets.iter().enumerate() {
        assert!(
            volume.1[i] > 0.01,
            "BL1944: volume popover shadow at {}px is too weak ({:.4}), expected > 0.01",
            offset,
            volume.1[i]
        );
    }
}

/// BL1944: all four popovers resolve to e2 elevation via layer_shadow_for().
#[test]
fn bl1944_all_popovers_resolve_to_e2_elevation() {
    for (_name, ns, _w, _h) in popovers() {
        let layers = layer_shadow_for(ShellKind::Launcher, ns, true);
        assert!(
            layers.is_some(),
            "BL1944: {} must have shadow layers (e2)",
            ns
        );
        let layers = layers.unwrap();
        // e2 has exactly 2 layers: contact + ambient
        assert_eq!(
            layers.len(),
            2,
            "BL1944: {} must have exactly 2 shadow layers (contact + ambient), got {}",
            ns,
            layers.len()
        );
        // Contact layer: y_offset ~1, blur ~2
        assert!(
            (layers[0].0 - 1.0).abs() < 0.5,
            "BL1944: {} contact layer y_offset must be ~1.0, got {}",
            ns,
            layers[0].0
        );
        assert!(
            (layers[0].1 - 2.0).abs() < 0.5,
            "BL1944: {} contact layer blur must be ~2.0, got {}",
            ns,
            layers[0].1
        );
        // Ambient layer: y_offset ~5-6, blur ~12-14
        assert!(
            layers[1].0 >= 4.0 && layers[1].0 <= 10.0, // (the dark look's e2 ambient is y 8, the status popovers' e2_l 10: BL4082)
            "BL1944: {} ambient layer y_offset must be 4-10, got {}",
            ns,
            layers[1].0
        );
        assert!(
            layers[1].1 >= 10.0 && layers[1].1 <= 24.0, // (the dark look's e2 ambient blur is 20, the status popovers' e2_l 24: BL4082)
            "BL1944: {} ambient layer blur must be 10-24, got {}",
            ns,
            layers[1].1
        );
    }
}