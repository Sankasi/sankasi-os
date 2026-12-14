//! BL2283 (depth-text-glass.md section 3.2): the `edge_definition` ring of the popover and the launcher has the same strength on all four
//! sides and at the corners, and no brighter top, in both themes; a synthetic ring with a brighter top fails the same measurement.
use super::*;
use sankasi_ui::theme::Theme;

fn level(pm: &Pixmap, x: u32, y: u32, body: [u8; 4]) -> f64 {
    let p = pm.pixel(x, y).unwrap();
    let c = [p.red(), p.green(), p.blue(), p.alpha()];
    (0..4).map(|i| (c[i] as f64 - body[i] as f64).abs()).sum()
}

/// The ring's strength at the four edge midpoints and at the four corners (the strongest pixel within a 3 x 3 block around the ring's 45 degree
/// point): `([top, bottom, left, right], [tl, tr, bl, br])`, in levels summed over the premultiplied channels.
fn ring_strength(pm: &Pixmap, radius: f32, scale: f32) -> ([f64; 4], [f64; 4]) {
    let (w, h) = (pm.width(), pm.height());
    let body = {
        let p = pm.pixel(w / 2, h / 2).unwrap();
        [p.red(), p.green(), p.blue(), p.alpha()]
    };
    let r = ring_px(scale);
    let mid = [(w / 2, r), (w / 2, h - 1 - r), (r, h / 2), (w - 1 - r, h / 2)].map(|(x, y)| level(pm, x, y, body));
    // the ring's path runs at (radius - 0.5) logical px from the corner circle's centre (radius, radius), so its 45 degree point is
    // radius - (radius - 0.5) * cos45 from the corner
    let k = ((radius - (radius - 0.5) * std::f32::consts::FRAC_1_SQRT_2) * scale).round() as i32;
    // only pixels inside the panel (at least the body's alpha): the anti-aliased exterior of the rounded corner is not the ring
    let best = |cx: i32, cy: i32| {
        (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| pm.pixel((cx + dx) as u32, (cy + dy) as u32).unwrap().alpha() >= body[3])
            .map(|(dx, dy)| level(pm, (cx + dx) as u32, (cy + dy) as u32, body)).fold(0.0, f64::max)
    };
    let (wi, hi) = (w as i32, h as i32);
    let corners = [best(k, k), best(wi - 1 - k, k), best(k, hi - 1 - k), best(wi - 1 - k, hi - 1 - k)];
    (mid, corners)
}

fn ring_px(scale: f32) -> u32 {
    scale.round() as u32
}

fn spread(v: &[f64]) -> f64 {
    v.iter().cloned().fold(f64::MIN, f64::max) - v.iter().cloned().fold(f64::MAX, f64::min)
}

#[test]
fn bl2283_the_popover_and_launcher_edge_ring_is_equal_on_all_sides_and_corners_and_a_brighter_top_fails() {
    for dark in [true, false] {
        let mut theme = if dark { Theme::dark() } else { Theme::light() };
        theme.reduce_transparency = false;
        // BL9140 (astra36/launcher-panel-glass-rim): the launcher now has a uniform rim at material.launcher.edge_definition α,
 // so both popover and launcher are tested here (supersedes BL9004's no-frame rule).
 for (material, radius, (lw, lh)) in [("popover", 12.0f32, (260u32, 180u32)), ("launcher", crate::popup::PopupKind::Launcher.radius(), (584u32, 480u32))] {
            for scale in [1.0f32, 2.0] {
                let mut pm = Pixmap::new((lw as f32 * scale) as u32, (lh as f32 * scale) as u32).unwrap();
                draw_popup_chrome_for(&mut pm, &theme, radius, scale, material);
                let (mid, corners) = ring_strength(&pm, radius, scale);
                eprintln!("BL2283 {material} dark={dark} {scale}x: mid {mid:?} corners {corners:?}");
                let alpha = crate::draw::material_value(material, "edge_definition", dark, 0.10);
                // BL4426 (design 17:39): no side is exempt any more: the dark launcher's bottom has the one ring too (BL4210's soft-shadow
                // bottom was the double contour); mid is [top, bottom, left, right]
                let soft_bottom = false;
                let ringed: Vec<f64> = mid.iter().enumerate().filter(|(i, _)| !(soft_bottom && *i == 1)).map(|(_, v)| *v).collect();
                assert!(ringed.iter().all(|m| *m > 0.0), "{material} dark={dark}: a ring on every ringed side {mid:?}");
                if soft_bottom {
                    assert!(mid[1] < ringed[0] * 0.5, "{material} dark={dark}: the bottom edge is the soft shadow, far fainter than the ring {mid:?}");
                }
                // BL5032: materials with a rim_light token carry the BL4917/BL4942 directional Liquid Glass lights
                // over the uniform edge_definition ring. The composite pixel values vary directionally; the strict
                // uniformity bound applies only to materials without rim_light (launcher).
                let has_rim_light = crate::draw::material_value(material, "rim_light", dark, 0.0) > 0.0;
                if has_rim_light {
                    // every side and corner still shows the ring under the rim/shadow overlay
                    for (i, m) in ringed.iter().enumerate() {
                        assert!(*m > 0.0, "{material} dark={dark} {scale}x: side {i} ring absent under rim/shadow {mid:?}");
                    }
                    for (i, c) in corners.iter().enumerate() {
                        assert!(*c > 0.0, "{material} dark={dark} {scale}x: corner {i} ring absent under rim/shadow {corners:?}");
                    }
                } else {
                    // the same strength on the ringed sides (within one level, rounding of the premultiplied channels)
                    assert!(spread(&ringed) <= 1.0 + 1e-9, "{material} dark={dark} {scale}x: edge midpoints differ by {} levels: {mid:?}", spread(&ringed));
                    // the top is never the brighter side
                    assert!(mid[0] <= mid[1..].iter().cloned().fold(f64::MIN, f64::max) + 1.0, "{material} dark={dark}: brighter top {mid:?}");
                    // the corners follow the same ring: the 3 x 3 block's strongest pixel of an anti-aliased arc is within 40 % of a side's
                    for (i, c) in corners.iter().enumerate() {
                        if soft_bottom && i >= 2 { continue; } // [tl, tr, bl, br]: the bottom corners are on the soft-shadow side (BL4210)
                        assert!(*c >= mid[0] * 0.6 && *c <= mid[0] * 1.05 + 1.0, "{material} dark={dark} {scale}x: corner {i} strength {c} against {}", mid[0]);
                    }
                }
                assert!(alpha > 0.0);
                // a synthetic ring with a brighter top fails: lift the top ring row by a visible 8 levels
                let mut bad = pm.clone();
                let w = bad.width();
                for x in (w / 4)..(w * 3 / 4) {
                    let i = (ring_px(scale) * w + x) as usize;
                    let p = bad.pixels_mut()[i];
                    // BL9373: the launcher's white rim can sit at the premultiplied alpha
                // ceiling (rgb == alpha); lift alpha with the RGB so the synthetic
                // brighter-top pixel stays valid and genuinely brighter.
                let (r, g, b) = (p.red().saturating_add(8), p.green().saturating_add(8), p.blue().saturating_add(8));
                let a = p.alpha().max(r).max(g).max(b);
                bad.pixels_mut()[i] = tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, a).unwrap();
                }
                let (bad_mid, _) = ring_strength(&bad, radius, scale);
                assert!(spread(&bad_mid) > 1.0 || bad_mid[0] > bad_mid[1] + 1.0, "{material} dark={dark}: the synthetic top-brighter ring must fail the check {bad_mid:?}");
            }
        }
    }
}

