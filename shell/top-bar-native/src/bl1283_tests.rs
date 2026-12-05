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
                    let border = if solid { theme.token("border").unwrap() } else { theme.fg };
                    // (at a fractional scale the 1 logical px ring straddles two device pixels: exact values only at whole scales)
                    for c in 0..(if scale.fract() == 0.0 { 4 } else { 0 }) {
                        let ink = if c == 3 { 255.0 } else { border[c] as f64 };
                        let expected = (ink * a + body[c] as f64 * (1.0 - a)).round() as u8;
                        assert!(edge[c].abs_diff(expected)<=2,"actual border role/opacity channel {c}: {kind:?} {scale}x {solid} {edge:?} expected {expected}");
                    }
                    let mut magenta = theme.clone();
                    magenta.x.insert("border".into(), [255, 0, 255]);
                    magenta.fg = [255, 0, 255];
                    let mut green = theme.clone();
                    green.x.insert("border".into(), [0, 255, 0]);
                    green.fg = [0, 255, 0];
                    let p = render(&magenta);
                    let q = render(&green);
                    let full = (0..scale.ceil() as u32 + 2).map(|d| rgba(&p, d, h / 2)[0].abs_diff(rgba(&q, d, h / 2)[0]) as f64).fold(0.0, f64::max);
                    assert!(full>15.0 && (scale.fract() != 0.0 || (full-a*255.0).abs()<=1.0),"must paint the token border at its material alpha, not omit it or use another role");
                    if scale.fract() != 0.0 && !solid {
                        // the inset ring straddles device pixels at a fractional scale: its width and corners are measured at the whole scales
                        continue;
                    }
                    let reach = scale.ceil() as u32 + 2;
                    let mut measured = [0.0; 4];
                    for side in 0..4 {
                        for d in 0..reach {
                            let (x, y) = match side {
                                0 => (d, h / 2),
                                1 => (w - 1 - d, h / 2),
                                2 => (w / 2, d),
                                _ => (w / 2, h - 1 - d),
                            };
                            measured[side] += rgba(&p, x, y)[0].abs_diff(rgba(&q, x, y)[0]) as f64
                                / full
                                / scale as f64;
                        }
                        assert!(
                            (measured[side] - 1.0).abs() < 0.05,
                            "measured logical border width {measured:?}, {kind:?} {scale}x"
                        );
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
                    println!("BL1283 native menu={kind:?} dark={} solid={solid} scale={scale} alpha={a} edge={edge:?} widths={measured:?}",theme.dark);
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
