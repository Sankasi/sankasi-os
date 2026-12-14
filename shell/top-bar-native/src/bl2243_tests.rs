//! BL2243 and BL2244 on the popover and launcher panels (docs/design/depth-text-glass.md section 3): the `edge_definition` line is one
//! uniform 1 px ring inside the rounded edge, the same on all four sides and at the corners, at the material's alpha; the top row equals the
//! side rows (no top highlight); and there is no ring under Reduce transparency.
use crate::draw::{draw_popup_chrome_for, popover_tint_colour};
use tiny_skia::Pixmap;

const W: u32 = 240;
const H: u32 = 160;
const R: f32 = 12.0;

fn lum(c: [u8; 3]) -> f64 {
    0.2126 * c[0] as f64 + 0.7152 * c[1] as f64 + 0.0722 * c[2] as f64
}

/// The straight colour of pixel (x, y) of a premultiplied pixmap.
fn at(pm: &Pixmap, x: u32, y: u32) -> ([u8; 3], u8) {
    let p = pm.pixel(x, y).unwrap().demultiply();
    ([p.red(), p.green(), p.blue()], p.alpha())
}

fn panel(theme: &sankasi_ui::theme::Theme, material: &str) -> Pixmap {
    let mut pm = Pixmap::new(W, H).unwrap();
    draw_popup_chrome_for(&mut pm, theme, R, 1.0, material);
    pm
}

/// The ring's effect on the pixel: its luma against the panel interior's, at the ring's four edge midpoints and four corner arcs.
fn ring_effects(pm: &Pixmap) -> ([f64; 4], [f64; 4], f64) {
    let inner = lum(at(pm, W / 2, H / 2).0);
    let e = |x: u32, y: u32| lum(at(pm, x, y).0) - inner;
    let mids = [e(W / 2, 1), e(W / 2, H - 2), e(1, H / 2), e(W - 2, H / 2)];
    // the corner arcs: the ring's centre line is R - 1.5 from each corner circle's centre (R, R) after the 1 px inset
    let d = (R - 1.5) * std::f32::consts::FRAC_1_SQRT_2;
    let (cx, cy) = (R, R);
    let c = |sx: f32, sy: f32| {
        let (px, py) = (if sx < 0.0 { cx - d } else { W as f32 - cx + d }, if sy < 0.0 { cy - d } else { H as f32 - cy + d });
        // the strongest of the 3 x 3 pixels around the arc's point (the ring is 1 px wide and anti-aliased on the curve)
        let (px, py) = (px.round() as i32, py.round() as i32);
        let mut best = 0.0f64;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let v = e((px + dx) as u32, (py + dy) as u32);
                if v.abs() > best.abs() {
                    best = v;
                }
            }
        }
        best
    };
    let corners = [c(-1.0, -1.0), c(1.0, -1.0), c(-1.0, 1.0), c(1.0, 1.0)];
    (mids, corners, inner)
}

#[test]
fn bl2243_the_popover_and_launcher_edge_is_uniform_at_the_material_alpha_and_absent_when_reduced() {
    for dark in [true, false] {
        let mut theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
        theme.reduce_transparency = false;
        // BL9140 (astra36/launcher-panel-glass-rim): both popover and launcher now have a uniform rim at their material's edge_definition α.
        for material in ["popover", "launcher"] {
            let alpha = crate::draw::material_value(material, "edge_definition", dark, 0.0) as f64;
            let expected = if material == "launcher" { 0.10 } else if dark { 0.10 } else { 0.14 };
            assert!((alpha - expected).abs() < 1e-6, "{material} dark={dark}: the spec's alpha {alpha} (expected {expected})");
            let pm = panel(&theme, material);
            let (mids, corners, inner) = ring_effects(&pm);
            // the ring moves the panel toward the text colour by `alpha` of the way
            // the ring is laid over the tint (alpha `tint`): the straight colour moves toward the text colour by e / (e + tint (1 - e))
            let tint = crate::draw::material_value(material, "tint_alpha", dark, 0.68) as f64;
            let weight = alpha / (alpha + tint * (1.0 - alpha));
            let want = weight * (lum(theme.fg) - lum(popover_tint_colour(&theme)));
            eprintln!("BL2243 {material} dark={dark}: midpoints {mids:?} corners {corners:?} (expected {want:.1})");
            // BL4426 (design 17:39): no side is exempt any more: the dark launcher's bottom has the one ring too (BL4210's soft-shadow bottom
            // was the double contour); mids = [top, bottom, left, right]
            let soft_bottom = false;
            let ringed: Vec<f64> = mids.iter().enumerate().filter(|(i, _)| !(soft_bottom && *i == 1)).map(|(_, v)| *v).collect();
            // BL5032: materials with a rim_light token (popover, control_centre, lock_card) carry the BL4917/BL4942
            // directional Liquid Glass lights over the uniform edge_definition ring — a white rim brightest at the
            // top-left fading to nothing at the bottom-right, plus a soft black inner shadow along the bottom. The
            // ring itself is still uniform; the composite pixel values vary because the lights add to or subtract
            // from it. Materials without rim_light (launcher) keep the strict uniformity bound.
            let has_rim_light = crate::draw::material_value(material, "rim_light", dark, 0.0) > 0.0;
            if has_rim_light {
                // the top-left corner is the brightest rim point; the bottom is dimmed by the inner shadow.
                // Corners still show the ring (anti-aliased arc) and the rim/shadow overlay; just verify presence.
                for (i, v) in corners.iter().enumerate() {
                    assert!(v.abs() > 5.0, "{material} dark={dark}: corner {i} ring effect {v} too faint under rim/shadow");
                }
                // the right side carries the most rim fade + least shadow, so it reads strongest; the bottom
                // carries the shadow, so it reads weakest. Just verify the ring is present on every side.
                for v in &ringed {
                    assert!(v.abs() > 5.0, "{material} dark={dark}: side ring effect {v} too faint under rim/shadow");
                }
            } else {
            if soft_bottom {
                assert!(mids[1].abs() < want.abs() * 0.5, "{material} dark={dark}: the bottom edge is the soft shadow {} against the ring {want}", mids[1]);
            }
            for v in &ringed {
                assert!((v - want).abs() <= 2.5, "{material} dark={dark}: ring effect {v} against {want}");
            }
                // uniform: the ringed sides within one level of every other, so no side (and not the top) is brighter
                let (lo, hi) = (ringed.iter().cloned().fold(f64::MAX, f64::min), ringed.iter().cloned().fold(f64::MIN, f64::max));
                assert!(hi - lo <= 1.0, "{material} dark={dark}: ring effect varies {lo}..{hi}");
                // the corners follow the rounded edge: the ring is there (sampled on the arc, so anti-aliasing takes part of it) and no
                // brighter than the sides
                for (i, v) in corners.iter().enumerate() {
                    if soft_bottom && i >= 2 { continue; } // [tl, tr, bl, br]: the bottom corners are on the soft-shadow side (BL4210)
                    assert!(v.abs() > want.abs() * 0.3 && v.abs() <= want.abs() + 2.5, "{material} dark={dark}: corner ring effect {v} against {want}");
                }
                // BL2244: the top inner row equals the side rows
                assert!((mids[0] - mids[2]).abs() <= 1.0 && (mids[0] - mids[3]).abs() <= 1.0, "{material}: the top row differs from the side rows");
            }
            assert!(inner.is_finite());
        }
        // Reduce transparency: opaque, and no ring at the inset line
        theme.reduce_transparency = true;
        // BL9140 (astra36/launcher-panel-glass-rim): both popover and launcher are tested under Reduce transparency (solid panel keeps its outline).
        for material in ["popover", "launcher"] {
            let pm = panel(&theme, material);
            let (mids, corners, _) = ring_effects(&pm);
            for v in mids.iter().chain(corners.iter()) {
                // (a solid panel keeps its plain outline, drawn at the outer edge: its anti-aliasing reaches the first inset row a little)
                assert!(v.abs() <= 8.0, "{material} dark={dark}: a ring under Reduce transparency: {v}");
            }
            assert_eq!(at(&pm, W / 2, H / 2).1, 255, "{material}: opaque");
        }
    }
}

/// BL2243/BL2244: the top bar draws no inner edge ring. BL5137/BL4916 added a
/// directional rim highlight at rows 0-1 (brightest top-left, fading across/down)
/// so those rows now differ from the body; the glass body below the rim must be
/// uniform (no inner contour line), and the bottom hairline remains the bar's
/// only structural edge line.
#[test]
fn bl2243_the_top_bar_has_no_inner_edge_ring_and_no_top_highlight() {
    for dark in [true, false] {
        let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
        let (pw, ph) = (400u32, 28u32);
        let mut pm = Pixmap::new(pw, ph).unwrap();
        crate::draw::draw_bar_material_for_test(&theme, false, &mut pm, pw as f32, ph as f32, 1.0);
        let row = |y: u32| (0..pw).map(|x| at(&pm, x, y).0).collect::<Vec<_>>();
        // BL5137: rows 0-1 carry the directional rim highlight and intentionally
        // differ from the body; verify the glass body is uniform (no inner edge).
        // BL5286/BL5591 (newer): the body is lit from the top (a vertical sheen), so rows differ from each other; what stays true is that
        // each row is uniform ACROSS the bar (no inner contour line at the sides)
        for y in [3u32, 4, 10] {
            let r = row(y);
            assert!(r[4..r.len() - 4].windows(2).all(|w| w[0] == w[1]), "dark={dark}: row {y} is uniform across the bar (no inner line at the sides)");
        }
        // The rim rows are brighter than the body on the left (top-left brightest)
        // and fade toward the right; just verify they exist and are not darker.
        let mid_x = pw / 2;
        let body_lum = lum(at(&pm, mid_x, 3).0);
        let rim_lum = lum(at(&pm, mid_x, 0).0);
        // BL5500: the rim is text_primary x 0.10 alpha, so it lifts the dark glass and (text_primary being dark ink) shades the light glass slightly
        if dark {
            assert!(rim_lum >= body_lum - 2.0, "dark={dark}: rim row 0 must not be darker than body ({rim_lum} vs {body_lum})");
        } else {
            // BL5591 (newer than BL5500): the rim is the white specular upper rim on both looks, so it lifts the light glass too
            assert!(rim_lum >= body_lum && rim_lum <= body_lum + 120.0, "dark={dark}: rim row 0 is a specular rim ({rim_lum} vs {body_lum})");
        }
    }
}

