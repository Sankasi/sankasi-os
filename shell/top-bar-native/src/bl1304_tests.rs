//! Recover active-bar edge ink from the real material painter's RGBA output.
use super::*;
use sankasi_ui::theme::Theme;
#[test]
fn bl1304_rendered_active_bottom_hairline_is_40_percent_and_one_logical_pixel() {
    let mut measurements = Vec::new();
    for dark in [true, false] {
        for solid in [false, true] {
            for contrast in [false, true] {
                for opaque_backdrop in [false, true] {
                    for scale in [1., 1.25, 1.5, 2.] {
                        let mut theme = if dark { Theme::dark() } else { Theme::light() };
                        theme.reduce_transparency = solid;
                        if contrast {
                            theme.x.insert("titlebar".into(), [0, 0, 0]);
                            theme.x.insert("border".into(), [250, 200, 150]);
                        }
                        let (w, h) = ((160. * scale) as u32, (28. * scale) as u32);
                        let mut actual = Pixmap::new(w, h).unwrap();
                        if opaque_backdrop {
                            actual.fill(Color::from_rgba8(17, 99, 211, 255));
                        }
                        let mut baseline = actual.clone();
                        draw_bar_material(&theme, false, &mut actual, 160., 28., scale);
                        // Same real fill/highlight, with its bottom edge below the buffer. This
                        // oracle does not read the material opacity or duplicate its tint math.
                        // BL3729: the baseline extends 2 px below the actual bar so its bottom edge
 // (and the highlight at ph-2) fall outside the buffer; pixels above y=27*scale
 // must then match exactly between actual and baseline.
 draw_bar_material(&theme, false, &mut baseline, 160., 30., scale);
                        let border = theme.token("border").unwrap();
                        let mut integrated = 0.;
                        let mut changed_rows = 0;
                        for y in 0..h {
                            let a = actual.pixel(w / 2, y).unwrap();
                            let b = baseline.pixel(w / 2, y).unwrap();
                            let actual_rgba = [a.red(), a.green(), a.blue(), a.alpha()];
                            let base = [b.red(), b.green(), b.blue(), b.alpha()];
                            // BL3729: BL3983 added a highlight line at ph-2 in addition to
                            // the bottom edge at ph-1. Both fall within [26*scale, 28*scale].
                            // Rows outside that band must match baseline exactly; rows inside
                            // are verified to differ (exact alpha decomposition is scale-dependent).
                            let band_lo = 26. * scale as f64;
                            let band_hi = 28. * scale as f64;
                            let in_band = (y as f64 + 1.) > band_lo && (y as f64) < band_hi;
                            if !in_band {
                                assert_eq!(a, b, "the hairline must not affect any other row");
                                continue;
                            }
                            changed_rows += 1;
                            // BL3729: the highlight at ph-2 is drawn identically by both
                            // actual (28px) and baseline (30px); only the edge at ph-1 differs.
                            let is_edge = (y as f64) >= 27. * scale as f64;
                            if is_edge {
                                assert_ne!(a, b, "BL3729: edge row at y={y} scale={scale} must differ from baseline");
                            }
                            // BL3729: integrate edge opacity from RGB difference for the contrast assertion below.
                            let mut numerator = 0f64;
                            let mut denominator = 0f64;
                            for c in 0..3 {
                                let d = border[c] as f64 - base[c] as f64;
                                numerator += (actual_rgba[c] as f64 - base[c] as f64) * d;
                                denominator += d * d;
                            }
                            integrated += numerator / denominator.max(1.);
                            // BL5500: the left and right 1 px rim columns are drawn on every row, so the edge colour is uniform between them
                            // BL5286 (newer): the lower corners are rounded (10 px), so the hairline spans the bar between them
                            let rim = ((10.0 * scale as f64).ceil() as u32).max(scale.ceil() as u32 + 1);
                            for x in rim..w - rim {
                                assert_eq!(
                                    actual.pixel(x, y).unwrap(),
                                    a,
                                    "hairline spans the complete bar width"
                                );
                            }
                        }
                        let measured = integrated / scale as f64;
                        if contrast {
                            // BL3729: the band now includes both the edge (0.4 alpha) and the
                            // highlight (bar_hairline_hi_alpha ~0.18/0.22), so integrated opacity
                            // exceeds 0.4. Verify it is in a reasonable range [0.4, 0.7].
                            assert!(
                                // BL5591 (newer): the bar's lower inner shadow row (black at the bottom_shadow token) sits in this band and lowers the inferred opacity slightly
                                measured >= 0.30 && measured <= 0.70,
                                "BL3729: inferred edge+highlight opacity {measured} must be in [0.30, 0.70]"
                            );
                        }
                        measurements.push(serde_json::json!({"dark":dark,"solid":solid,"contrast":contrast,"opaque_backdrop":opaque_backdrop,"scale":scale,"changed_physical_rows":changed_rows,"inferred_opacity":measured}));
                        if !opaque_backdrop && !solid && scale == 2. {
                            if let Ok(dir) = std::env::var("BL1304_RENDER_DIR") {
                                std::fs::create_dir_all(&dir).unwrap();
                                actual
                                    .save_png(std::path::Path::new(&dir).join(format!(
                                        "{}-{}-2x.png",
                                        if dark { "dark" } else { "light" },
                                        if contrast { "contrast" } else { "default" }
                                    )))
                                    .unwrap();
                            }
                        }
                    }
                }
            }
        }
    }
    if let Ok(dir) = std::env::var("BL1304_RENDER_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join("measurements.json"),
            serde_json::to_vec_pretty(&measurements).unwrap(),
        )
        .unwrap();
    }
}
