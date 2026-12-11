//! Measure the production chrome's RGBA bands and recover its painted arc radius.
use super::*;
use crate::popup::PopupKind;

fn over(dst: [f64; 4], color: [u8; 3], alpha: f64) -> [f64; 4] {
    let alpha = (alpha * 255.0).round() / 255.0;
    [
        (color[0] as f64 * alpha + dst[0] * (1.0 - alpha)).round(),
        (color[1] as f64 * alpha + dst[1] * (1.0 - alpha)).round(),
        (color[2] as f64 * alpha + dst[2] * (1.0 - alpha)).round(),
        (255.0 * alpha + dst[3] * (1.0 - alpha)).round(),
    ]
}

fn radius(pm: &Pixmap, scale: f64, t: f64, e: f64) -> f64 {
    let mut estimates = Vec::new();
    for y in 0..(24.0 * scale) as u32 {
        for x in 0..(24.0 * scale) as u32 {
            let alpha = pm.pixel(x, y).unwrap().alpha() as f64 / 255.0;
            if !(0.06..0.62).contains(&alpha) {
                continue;
            }
            // Outer partial pixels contain tint and the one-pixel edge ring.
            // Invert their source-over alpha to recover actual covered area.
            let c = if e > 0.0 {
                ((t + e) - ((t + e).powi(2) - 4.0 * t * e * alpha).max(0.0).sqrt()) / (2.0 * t * e)
            } else {
                alpha / t
            };
            if !(0.03..0.90).contains(&c) {
                continue;
            }
            let (u, v) = (x as f64 + 0.5, y as f64 + 0.5);
            if u <= 0.5 || v <= 0.5 {
                continue;
            }
            let d = 0.5 - c;
            let sum = u + v + d;
            let disc = sum * sum - (u * u + v * v - d * d);
            if disc < 0.0 {
                continue;
            }
            let r = (sum + disc.sqrt()) / scale;
            if r >= 2.0 && r <= 24.0 {
                estimates.push(r);
            }
        }
    }
    assert!(
        estimates.len() >= 4,
        "measure curved partial pixels, not constant radius roles"
    );
    estimates.sort_by(f64::total_cmp);
    estimates[estimates.len() / 2]
}
#[test]
fn bl1382_popover_rgba_measures_semantic_fill_one_pixel_edge_and_material_rings() {
    let mut records = Vec::new();
    let out = std::env::temp_dir().join(format!("sankasi-bl1382-pixels-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    for dark in [true, false] {
        for solid in [false, true] {
            for scale in [1.0_f32, 1.25, 1.5, 2.0] {
                let mut theme = if dark {
                    sankasi_ui::theme::Theme::dark()
                } else {
                    sankasi_ui::theme::Theme::light()
                };
                theme.reduce_transparency = solid;
                // Real custom-theme overrides distinguish the semantic surface from legacy aliases.
                theme.x.insert("popover".into(), if dark { [35, 53, 77] } else { [226, 235, 249] });
                theme.x.insert("overlay".into(), [90, 130, 170]);
                // BL4314 (after BL4201): the popover's tint is the material's own colour (material.popover.tint_rgb: [16, 16, 22] on the dark look), what popover_tint_colour_for
                // gives; the semantic `popover` override above only reaches a look whose material has no tint_rgb (the light one). The bands are measured against that tint.
                let tint = crate::draw::popover_tint_colour_for(&theme, "popover");
                let mode = if dark { "dark" } else { "light" };
                let m = &sankasi_ui::theme::tokens()["material"]["popover"];
                let t = if solid {
                    1.0
                } else {
                    m["tint_alpha"][mode].as_f64().unwrap()
                };
                // Reduce transparency keeps a plain outline at 0.14; the glass panel has the inset edge_definition ring (text colour) instead
                let e = if solid { 0.14 } else { 0.0 };
                let hi = if solid { 0.0 } else { m["edge_definition"][mode].as_f64().unwrap() };
                for kind in [
                    PopupKind::HubMenu,
                    PopupKind::AppMenu,
                    PopupKind::WifiMenu,
                    PopupKind::VolumeMenu,
                    PopupKind::Notifications,
                    PopupKind::ControlCentre,
                    PopupKind::Calendar,
                    PopupKind::BatteryMenu,
                    PopupKind::KeyboardSwitcher,
                    PopupKind::UserMenu,
                    PopupKind::TrayMenu,
                    PopupKind::TrayOverflow,
                    PopupKind::Launcher,
                ] {
                    let mut pm =
                        Pixmap::new((160.0 * scale) as u32, (120.0 * scale) as u32).unwrap();
                    draw_popup_chrome(&mut pm, &theme, kind.radius(), scale);
                    let border = theme.token("border").unwrap();
                    let light = theme.fg;
                    // Independent axis-aligned bands use Skia's coverage pipeline
                    // at fractional edges, without the production rounded paths.
                    let mut axis = Pixmap::new(pm.width(), pm.height()).unwrap();
                    for (top, height, color, alpha) in [
                        (0.0, 120.0, tint, t),
                        (0.0, 1.0, border, e),
                        (1.0, 1.0, light, hi),
                    ] {
                        let mut paint = Paint::default();
                        paint.set_color_rgba8(
                            color[0],
                            color[1],
                            color[2],
                            (alpha * 255.0).round() as u8,
                        );
                        let rect = tiny_skia::Rect::from_xywh(
                            0.0,
                            top * scale,
                            pm.width() as f32,
                            height * scale,
                        )
                        .unwrap();
                        axis.fill_rect(rect, &paint, Transform::identity(), None);
                    }
                    for py in 0..(4.0 * scale).ceil() as u32 {
                        let top = py as f64 / scale as f64;
                        let bottom = (py + 1) as f64 / scale as f64;
                        let band =
                            |a: f64, b: f64| (bottom.min(b) - top.max(a)).max(0.0) * scale as f64;
                        let expected = over(
                            over(over([0.0; 4], tint, t), border, e * band(0.0, 1.0)),
                            light,
                            hi * band(1.0, 2.0),
                        );
                        let p = pm.pixel(pm.width() / 2, py).unwrap();
                        let actual = [p.red(), p.green(), p.blue(), p.alpha()];
                        let p = axis.pixel(axis.width() / 2, py).unwrap();
                        let axis_rgba = [p.red(), p.green(), p.blue(), p.alpha()];
                        assert!((0..4).all(|c|actual[c].abs_diff(axis_rgba[c])<=2),"{kind:?} {scale}x: rounded straight-edge band {actual:?} differs from independent axis bands {axis_rgba:?}");
                        if scale.fract() == 0.0 {
                            assert!((0..4).all(|c|(actual[c] as f64-expected[c]).abs()<=2.0),
                                "{kind:?} {mode} {scale}x solid={solid} y={py}: material band {actual:?} vs {expected:?}");
                        }
                    }
                    let measured = radius(&pm, scale as f64, t, e);
                    // BL5212: the launcher panel corner is 18 px (lg), was 20 (xl)
                    let want = if kind == PopupKind::Launcher {
                        18.0
                    } else {
                        10.0
                    };
                    assert!(
                        (measured - want).abs() * scale as f64 <= 0.5,
                        "{kind:?} {scale}x: actual painted radius {measured}, expected {want}"
                    );
                    assert_eq!(
                        pm.pixel(0, 0).unwrap().alpha(),
                        0,
                        "corner must cut out fill and rings"
                    );
                    records.push(serde_json::json!({"kind":format!("{kind:?}"),"dark":dark,"solid":solid,"scale":scale,"measured_radius":measured,"expected_radius":want}));
                    if kind == PopupKind::VolumeMenu && scale == 2.0 && !solid {
                        pm.save_png(out.join(format!("chrome-{mode}-2x.png")))
                            .unwrap();
                    }
                }
            }
        }
    }
    std::fs::write(
        out.join("chrome-measurements.json"),
        serde_json::to_vec_pretty(&records).unwrap(),
    )
    .unwrap();
    eprintln!("BL1382 pixel evidence {}", out.display());
}
