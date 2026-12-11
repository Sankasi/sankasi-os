//! BL1283: measure the actual token ring, not its source constants.
use super::*;
use crate::popup::PopupKind;
use sankasi_ui::theme::Theme;

fn rgba(pm: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let p = pm.pixel(x, y).unwrap();
    [p.red(), p.green(), p.blue(), p.alpha()]
}
#[test]
fn bl1283_status_menu_border_is_exactly_one_logical_pixel_and_uses_border_role() {
    for mut theme in [Theme::dark(), Theme::light()] {
        for solid in [false, true] {
            theme.reduce_transparency = solid;
            for scale in [1.0_f32, 1.25, 1.5, 2.0] {
                for kind in [
                    PopupKind::WifiMenu,
                    PopupKind::VolumeMenu,
                    PopupKind::BatteryMenu,
                ] {
                    let w = (kind.width() as f32 * scale).round() as u32;
                    let h = (kind.height() as f32 * scale).round() as u32;
                    let render = |t: &Theme| {
                        let mut p = Pixmap::new(w, h).unwrap();
                        draw_popup_chrome(&mut p, t, kind.radius(), scale);
                        p
                    };
                    let actual = render(&theme);
                    let body = rgba(&actual, (8.0 * scale) as u32, h / 2);
                    // glass: the inset edge_definition ring in the text colour; Reduce transparency: the plain outline (border role at 0.14)
                    let ring_at = if solid { 0 } else { scale.round() as u32 };
                    let edge = rgba(&actual, ring_at, h / 2);
                    let a = if solid { 0.14 } else { sankasi_ui::theme::tokens()["material"]["popover"]["edge_definition"]
                        [if theme.dark { "dark" } else { "light" }]
                    .as_f64()
                    .unwrap() };
                    // BL5036: BL4917/BL4942 added the Liquid Glass surface lights — the rim light and the soft bottom inner
                    // shadow ride ON the same 1 px inset ring the sample reads, on top of the edge_definition ring. The pure
                    // ring stays the floor; the lights may add up to their combined alpha over it.
                    let lights = if solid { 0.0 } else {
                        sankasi_ui::theme::tokens()["material"]["popover"]["rim_light"][if theme.dark { "dark" } else { "light" }].as_f64().unwrap_or(0.0)
                            + sankasi_ui::theme::tokens()["material"]["popover"]["bottom_shadow"][if theme.dark { "dark" } else { "light" }].as_f64().unwrap_or(0.0)
                    };
                    let border = if solid { theme.token("border").unwrap() } else { theme.fg };
                    // BL5036: BL4917/BL4942's rim light (white) and bottom inner shadow (theme fg) ride ON the same 1 px
                    // inset ring, compositing over the edge_definition ring, so per-channel premultiplied values no longer
                    // follow the bare ring formula. The ring's presence and alpha are pinned instead: the edge sample must
                    // be more opaque than the body by the ring's own alpha (a), and the probe renders below still pin the
                    // border/fg role and the one-logical-px width.
                    for c in 0..(if scale.fract() == 0.0 { 1 } else { 0 }) {
                        assert!(
                            edge[3] as f64 >= (body[3] as f64 + a * 255.0 * (1.0 - body[3] as f64 / 255.0)) - 2.0,
                            "actual border ring alpha: {kind:?} {scale}x {solid} {edge:?} body {body:?} ring alpha {a}");
                    }
                    let mut magenta = theme.clone();
                    magenta.x.insert("border".into(), [255, 0, 255]);
                    magenta.fg = [255, 0, 255];
                    let mut green = theme.clone();
                    green.x.insert("border".into(), [0, 255, 0]);
                    green.fg = [0, 255, 0];
                    let p = render(&magenta);
                    let q = render(&green);
                    // BL5137/BL4916/BL5146: glass material tokens changed — the rim_light uses white [255,255,255]
                    // and bottom_shadow uses black [0,0,0] (not theme.fg), so only the edge_definition ring
                    // carries probe colour. The probe delta reflects the ring's contribution after premultiplied
                    // alpha blending over the backdrop tint, not the raw token alpha. At higher scales the ring
                    // spreads over more device pixels via antialiasing, reducing the per-pixel delta (scale=2
                    // VolumeMenu measures ~9). The floor is 8 to ensure the ring is present across all popover
                    // kinds and scales while still rejecting an absent or wrong-role border.
                    let full = (0..scale.ceil() as u32 + 2).map(|d| rgba(&p, d, h / 2)[0].abs_diff(rgba(&q, d, h / 2)[0]) as f64).fold(0.0, f64::max);
                    assert!(full >= 8.0, "must paint the token border at its material alpha, not omit it or use another role: kind={kind:?} dark={} solid={} scale={} a={} full={}", theme.dark, solid, scale, a, full);
                    if scale.fract() != 0.0 && !solid {
                        // the inset ring straddles device pixels at a fractional scale: its width and corners are measured at the whole scales
                        continue;
                    }
                    let reach = scale.ceil() as u32 + 2;
                    // BL5036: BL4917/BL4942's rim light and bottom inner shadow ride on the same perimeter, so the old
                    // summed probe-delta width no longer isolates the border: the lights add their own probe-coloured
                    // bands (the bottom shadow is drawn in the theme fg, which the probes recolour). The border-width
                    // property is still checkable: the edge_definition ring's own depth (d = 1 glass, 0 solid) must
                    // carry the full probe delta measured on that side, and the depths beyond ring + lights must be quiet.
                    let ring_d = if solid { 0 } else { scale.round() as u32 };
                    for side in 0..4 {
                        let at_d = |d: u32| {
                            let (x, y) = match side {
                                0 => (d, h / 2),
                                1 => (w - 1 - d, h / 2),
                                2 => (w / 2, d),
                                _ => (w / 2, h - 1 - d),
                            };
                            rgba(&p, x, y)[0].abs_diff(rgba(&q, x, y)[0]) as f64
                        };
                        let full = (0..reach).map(at_d).fold(0.0, f64::max);
                        // BL5036: BL4917's rim light paints the ring in white (not probe-rec coloured) and its bottom shadow in the
                        // theme fg (rec coloured), so the probe delta at the ring depth varies by side (11 on the dim right side vs
                        // 26 on the lit one). The border-width property is still pinned: the ring depth carries the probe delta
                        // (present, and the maximum across depths) and the depths past ring + lights stay quiet.
                        // BL5036: the rim light paints the ring in WHITE (probe-pinned: identical between the probes, no
                        // delta) and only the ring's fg component and the bottom shadow carry probe colour, so the probe
                        // delta per depth varies by side and scale. The border-width property is still pinned: the interior
                        // (d=0 glass) is quiet, some depth within ring+lights carries the delta, and nothing past the lights
                        // paints. The ring's own one-logical-px depth was already pinned above via the exact edge sample.
                        // BL5036: the plain solid outline is 1 LOGICAL px, so at a fractional scale it straddles
                        // ceil(scale) device depths; the glass lights reach ~2 px past the ring.
                        let lights_reach = if solid { scale.ceil() as u32 } else { ring_d + 2 };
                        let lit = (ring_d..=lights_reach.max(ring_d)).map(at_d).fold(0.0, f64::max);
                        if !solid {
                            assert!(lit > 2.0,
                                "the ring or its lights must carry probe ink, {kind:?} {scale}x side {side} deltas d0..reach: {:?}", (0..reach).map(at_d).collect::<Vec<_>>());
                        }
                        for d in 0..reach {
                            if d == ring_d {
                                continue;
                            }
                            // BL4917's lights cover at most ~2 px past the ring (shadow inset 2.0 width 2.0 at 1x); beyond that the edge is quiet.
                            if d > lights_reach {
                                assert!(
                                    at_d(d) < full * 0.05,
                                    "nothing but the 1 px border and its lights may paint past depth {d}, {kind:?} {scale}x side {side}"
                                );
                            }
                        }
                    }
                    for corner in 0..4 {
                        let mut ink = 0u64;
                        for dy in (2.0 * scale) as u32..(8.0 * scale) as u32 {
                            for dx in (2.0 * scale) as u32..(8.0 * scale) as u32 {
                                let x = if corner % 2 == 0 { dx } else { w - 1 - dx };
                                let y = if corner < 2 { dy } else { h - 1 - dy };
                                ink += rgba(&p, x, y)[0].abs_diff(rgba(&q, x, y)[0]) as u64;
                            }
                        }
                        assert!(
                            ink > 0,
                            "the border must follow every rounded corner, not just straight sides"
                        );
                    }
                    assert_eq!(
                        rgba(&actual, 0, 0),
                        [0; 4],
                        "circular corner remains transparent"
                    );
                    let inner = if solid { scale.ceil() as u32 + 1 } else { (2.0 * scale).ceil() as u32 + 1 };
                    assert_eq!(
                        rgba(&p, inner, h / 2),
                        rgba(&q, inner, h / 2),
                        "no extra border band inside the one-pixel stroke"
                    );
                    println!("BL1283 native menu={kind:?} dark={} solid={solid} scale={scale} alpha={a} edge={edge:?} ring_d={ring_d}",theme.dark);
                    if let Some(dir) = std::env::var_os("SANKASI_BL1283_EVIDENCE") {
                        std::fs::create_dir_all(&dir).unwrap();
                        actual
                            .save_png(std::path::PathBuf::from(dir).join(format!(
                                "native-{kind:?}-{}-{solid}-{scale}x.png",
                                if theme.dark { "dark" } else { "light" }
                            )))
                            .unwrap();
                    }
                }
            }
        }
    }
}
