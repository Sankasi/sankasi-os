//! Fit circular corner radii from the real native/Skia raster output.
use sankasi_toolkit::{
    controls, controls_skia, glass,
    render::{u32_to_rgb, Renderer},
    text::FontCache,
    widgets::Card,
};
use sankasi_ui::theme::Theme;
use tiny_skia::{Color, Pixmap};

const RECT: (f64, f64, f64, f64) = (12.0, 12.0, 96.0, 64.0);

fn sample(frame: &Renderer, x: usize, y: usize, channel: usize) -> u8 {
    u32_to_rgb(frame.pixels()[y * frame.size_px().0 as usize + x])[channel]
}

/// For partially covered pixels on a corner's diagonal arc, invert the circle
/// equation. Coverage supplies the signed distance from the pixel centre;
/// solving (r-u)^2+(r-v)^2=(r+d)^2 recovers the painted radius. The median
/// uses the unmarked right corners and the left corners above/below the leading
/// marker. Straight-edge AA samples carry no radius information.
fn radius_from_pixels(
    rect: (f64, f64, f64, f64),
    scale: f64,
    peak: f64,
    pixel: impl Fn(usize, usize) -> u8,
) -> (f64, usize) {
    radius_from_corner_pixels(rect, scale, peak, None, pixel)
}

fn radius_from_corner_pixels(
    rect: (f64, f64, f64, f64),
    scale: f64,
    peak: f64,
    corner: Option<(bool, bool)>,
    pixel: impl Fn(usize, usize) -> u8,
) -> (f64, usize) {
    let (x, y, w, h) = rect;
    let (left, top, right, bottom) = (x * scale, y * scale, (x + w) * scale, (y + h) * scale);
    let cap = w.min(h) * scale / 2.0;
    let mut estimates = Vec::new();
    for py in top.floor() as usize..bottom.ceil() as usize {
        for px in left.floor() as usize..right.ceil() as usize {
            if let Some((left_side, top_side)) = corner {
                if (px as f64 + 0.5 < (left + right) / 2.0) != left_side
                    || (py as f64 + 0.5 < (top + bottom) / 2.0) != top_side
                {
                    continue;
                }
            }
            let u = (px as f64 + 0.5 - left).min(right - px as f64 - 0.5);
            let v = (py as f64 + 0.5 - top).min(bottom - py as f64 - 0.5);
            if (px as f64 + 0.5 < (left + right) / 2.0 && v >= 7.5 * scale)
                || u <= 0.0
                || v <= 0.0
                || u > cap
                || v > cap
            {
                continue;
            }
            let coverage = pixel(px, py) as f64 / peak;
            if !(0.02..0.98).contains(&coverage) {
                continue;
            }
            let flat_coverage = (0.5 + u).min(0.5 + v).clamp(0.0, 1.0);
            if flat_coverage - coverage <= 0.01 {
                continue;
            }
            let d = 0.5 - coverage;
            let sum = u + v + d;
            let disc = sum * sum - (u * u + v * v - d * d);
            if disc < 0.0 {
                continue;
            }
            let radius = sum + disc.sqrt();
            if radius > 0.0 && radius <= cap + 0.5 {
                estimates.push(radius / scale);
            }
        }
    }
    assert!(
        estimates.len() >= 4,
        "no measurable curved silhouette in actual pixels: {} samples, rect={rect:?}, scale={scale}",
        estimates.len()
    );
    estimates.sort_by(f64::total_cmp);
    (estimates[estimates.len() / 2], estimates.len())
}

fn assert_radius(measured: (f64, usize), expected: f64, scale: f64, name: &str) {
    // Up to 0.4 physical pixel accounts for Skia's area coverage vs the native
    // distance-field AA. This still rejects a one-logical-pixel radius error.
    assert!(
        (measured.0 - expected).abs() <= 0.4 / scale,
        "{name} at {scale}x: radius from {} actual edge samples is {:.5}, expected {expected}",
        measured.1,
        measured.0
    );
}

fn mono() -> Theme {
    let mut theme = Theme::named("obsidian-black");
    theme.bg = [255; 3];
    theme.panel = [255; 3];
    theme.line = [255; 3];
    theme.x.insert("border".into(), [255; 3]);
    theme
}

fn record(
    records: &mut Vec<serde_json::Value>,
    name: &str,
    backend: &str,
    scale: f64,
    expected: f64,
    actual: (f64, usize),
) {
    assert_radius(actual, expected, scale, name);
    records.push(
        serde_json::json!({"name":name,"backend":backend,"scale":scale,
        "expected_radius":expected,"measured_radius":actual.0,"edge_samples":actual.1}),
    );
}

fn save(records: &[serde_json::Value], name: &str) {
    let dir = std::env::temp_dir().join(format!("sankasi-bl1358-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), serde_json::to_vec_pretty(records).unwrap()).unwrap();
    eprintln!("BL1358 measured output: {}", dir.display());
}

#[test]
fn bl1358_role_steps_are_visible_in_both_rasterizers() {
    let mut records = Vec::new();
    for (role, expected) in [
        ("check", 4.0),
        ("badge", 6.0),
        ("control", 10.0),
        ("card", 14.0),
        ("dialog", 20.0),
        ("switch", 32.0),
    ] {
        for scale in [1.0_f64, 1.25, 1.5, 2.0] {
            let mut native = Renderer::new_scaled_f(128, 88, scale as f32);
            native.clear([0; 3]);
            controls::aa_round_rect(
                &mut native,
                12.0,
                12.0,
                96.0,
                64.0,
                controls::spec::radius(role),
                [255; 3],
            );

            let measured = radius_from_pixels(RECT, scale, 255.0, |x, y| sample(&native, x, y, 0));
            record(&mut records, role, "native", scale, expected, measured);
            let mut skia = Pixmap::new(native.size_px().0, native.size_px().1).unwrap();
            skia.fill(Color::BLACK);
            controls_skia::fill_round_rect(
                &mut skia,
                scale as f32,
                12.0,
                12.0,
                96.0,
                64.0,
                controls::spec::radius(role),
                [255; 3],
                1.0,
            );

            let measured = radius_from_pixels(RECT, scale, 255.0, |x, y| {
                skia.pixel(x as u32, y as u32).unwrap().red()
            });
            record(&mut records, role, "skia", scale, expected, measured);
        }
    }
    save(&records, "role-radii.json");
}

fn save_gallery() {
    use sankasi_toolkit::{render::u32_to_rgb, text::draw_text_baseline};
    let dir = std::env::temp_dir().join(format!("sankasi-bl1358-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["obsidian-black", "sankasi-silver"] {
        let theme = Theme::named(name);
        let mut image = Renderer::new_scaled_f(640, 288, 2.0);
        image.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        Card::new(20, 20, 260, 140).draw(&mut image, &theme, &mut font);
        controls::draw_selected_row_surface_in_card(
            &mut image, &theme, 20, 20, 260, 140, true, true, true,
        );
        draw_text_baseline(
            &mut image,
            &mut font,
            44,
            58,
            "Nested selection",
            controls::selected_row_solid_fg(&theme),
        );
        draw_text_baseline(
            &mut image,
            &mut font,
            44,
            86,
            "14 px outer / 10 px inner",
            controls::selected_row_solid_fg(&theme),
        );
        glass::glass_panel(&mut image, &theme, 320, 20, 280, 140);
        draw_text_baseline(
            &mut image,
            &mut font,
            344,
            58,
            "Glass card — 14 px",
            theme.fg,
        );
        draw_text_baseline(
            &mut image,
            &mut font,
            344,
            86,
            "13 px inner / 1 px border",
            theme.fg,
        );
        for (i, (role, label)) in [
            ("check", "xs = 4"),
            ("badge", "sm = 6"),
            ("control", "md = 10"),
            ("card", "lg = 14"),
            ("dialog", "xl = 20"),
            ("switch", "pill"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 20 + i as i32 * 88;
            controls::aa_round_rect(
                &mut image,
                x as f32,
                184.0,
                if i == 5 { 120.0 } else { 64.0 },
                64.0,
                controls::spec::radius(role),
                controls::raised(&theme),
            );
            draw_text_baseline(&mut image, &mut font, x, 270, label, theme.fg);
        }
        let (w, h) = image.size_px();
        let mut png = Pixmap::new(w, h).unwrap();
        for (rgba, &pixel) in png.data_mut().chunks_exact_mut(4).zip(image.pixels()) {
            let [r, g, b] = u32_to_rgb(pixel);
            rgba.copy_from_slice(&[r, g, b, 255]);
        }
        png.save_png(dir.join(format!("{name}-radius-roles-2x.png")))
            .unwrap();
    }
}

#[test]
fn bl1358_real_card_and_glass_panel_use_fourteen_pixel_corners() {
    let mut records = Vec::new();
    let mut font = FontCache::new(13.0);
    for scale in [1.0_f64, 1.25, 1.5, 2.0] {
        let theme = mono();
        let mut card = Renderer::new_scaled_f(128, 88, scale as f32);
        card.clear([0; 3]);
        let content = Card::new(12, 12, 96, 64).draw(&mut card, &theme, &mut font);
        assert_eq!(content, (28, 28, 64, 32), "keep the card's content layout");

        let measured = radius_from_pixels(RECT, scale, 255.0, |x, y| sample(&card, x, y, 0));
        record(&mut records, "Card outer", "native", scale, 14.0, measured);
        let mut panel = Renderer::new_scaled_f(128, 88, scale as f32);
        panel.clear([0; 3]);
        assert_eq!(
            glass::glass_panel(&mut panel, &theme, 12, 12, 96, 64),
            (36, 36, 48, 16)
        );
        // A straight border pixel calibrates the real 90%-opaque edge. Black
        // shadows over a black backing do not contaminate the silhouette.
        let peak = sample(
            &panel,
            (60.0 * scale).floor() as usize,
            (12.0 * scale).floor() as usize,
            0,
        ) as f64;

        let measured = radius_from_pixels(RECT, scale, peak, |x, y| sample(&panel, x, y, 0));
        record(
            &mut records,
            "Glass card outer",
            "native",
            scale,
            14.0,
            measured,
        );
        let mut inner_theme = mono();
        inner_theme.line = [0; 3];
        inner_theme.x.insert("border".into(), [0; 3]);
        let mut inner_card = Renderer::new_scaled_f(128, 88, scale as f32);
        inner_card.clear([0; 3]);
        Card::new(12, 12, 96, 64).draw(&mut inner_card, &inner_theme, &mut font);
        let inner = radius_from_pixels((13.0, 13.0, 94.0, 62.0), scale, 255.0, |x, y| {
            sample(&inner_card, x, y, 0)
        });
        record(&mut records, "Card inner", "native", scale, 13.0, inner);
        assert!(
            (12.0 + 14.0 - (13.0 + inner.0)).abs() <= 0.4 / scale,
            "card inner and outer arc centres coincide"
        );
        let mut inner_panel = Renderer::new_scaled_f(128, 88, scale as f32);
        inner_panel.clear([0; 3]);
        glass::glass_panel(&mut inner_panel, &inner_theme, 12, 12, 96, 64);
        let peak = sample(
            &inner_panel,
            (60.0 * scale) as usize,
            (44.0 * scale) as usize,
            0,
        ) as f64;
        let inner = radius_from_pixels((13.0, 13.0, 94.0, 62.0), scale, peak, |x, y| {
            sample(&inner_panel, x, y, 0)
        });
        record(
            &mut records,
            "Glass card inner",
            "native",
            scale,
            13.0,
            inner,
        );
        assert!(
            (12.0 + 14.0 - (13.0 + inner.0)).abs() <= 0.4 / scale,
            "glass inner and outer arc centres coincide"
        );
    }
    save(&records, "card-radii.json");
    save_gallery();
}

#[test]
fn bl1358_nested_card_selection_and_small_outline_keep_concentric_radii_and_two_pixel_floor() {
    let mut records = Vec::new();
    let mut font = FontCache::new(13.0);
    for scale in [1.0_f64, 1.25, 1.5, 2.0] {
        let mut theme = mono();
        theme.panel = [255, 0, 0];
        theme.x.insert("border".into(), [255, 0, 0]);
        theme.x.insert("selected".into(), [255; 3]);
        theme.accent = [90, 110, 150];
        let mut frame = Renderer::new_scaled_f(128, 88, scale as f32);
        frame.clear([0; 3]);
        Card::new(12, 12, 96, 64).draw(&mut frame, &theme, &mut font);
        controls::draw_selected_row_surface_in_card(
            &mut frame, &theme, 12, 12, 96, 64, true, true, true,
        );
        let outer = radius_from_pixels(RECT, scale, 255.0, |x, y| sample(&frame, x, y, 0));
        let inner = radius_from_pixels((16.0, 16.0, 88.0, 56.0), scale, 255.0, |x, y| {
            sample(&frame, x, y, 1)
        });
        record(
            &mut records,
            "Nested card outer",
            "native",
            scale,
            14.0,
            outer,
        );
        record(
            &mut records,
            "Nested selection inner",
            "native",
            scale,
            10.0,
            inner,
        );
        assert!(
            (12.0 + outer.0 - (16.0 + inner.0)).abs() <= 0.4 / scale,
            "painted arc centres must coincide"
        );
        for outer in [2.0_f32, 4.0, 6.0, 10.0, 14.0, 20.0] {
            let expected = (outer as f64 - 1.0).max(2.0);
            let mut theme = mono();
            theme.fg = [0; 3];
            theme.x.insert("selected".into(), [255; 3]);
            theme.accent = [90, 110, 150];
            let mut native = Renderer::new_scaled_f(128, 88, scale as f32);
            native.clear([0; 3]);
            controls::draw_selected_row_solid_with_radius(
                &mut native,
                &theme,
                12,
                12,
                96,
                64,
                outer,
            );

            let measured = radius_from_pixels((13.0, 13.0, 94.0, 62.0), scale, 255.0, |x, y| {
                sample(&native, x, y, 0)
            });
            record(
                &mut records,
                &format!("Selection inner for outer {outer}"),
                "native",
                scale,
                expected,
                measured,
            );
            let mut skia = Pixmap::new(native.size_px().0, native.size_px().1).unwrap();
            skia.fill(Color::BLACK);
            controls_skia::draw_selected_row_colors_with_radius(
                &mut skia,
                scale as f32,
                (12.0, 12.0, 96.0, 64.0),
                [255; 3],
                [0; 3],
                [0; 3],
                outer,
            );

            let measured = radius_from_pixels((13.0, 13.0, 94.0, 62.0), scale, 255.0, |x, y| {
                skia.pixel(x as u32, y as u32).unwrap().red()
            });
            record(
                &mut records,
                &format!("Selection inner for outer {outer}"),
                "skia",
                scale,
                expected,
                measured,
            );
        }
    }
    save(&records, "nested-radii.json");
}

#[test]
fn bl1358_each_individual_corner_meets_the_same_physical_radius_bound() {
    let scale = 4.0_f64;
    let mut records = Vec::new();
    for (role, expected) in [
        ("check", 4.0),
        ("badge", 6.0),
        ("control", 10.0),
        ("card", 14.0),
        ("dialog", 20.0),
        ("switch", 32.0),
    ] {
        let mut native = Renderer::new_scaled_f(128, 88, scale as f32);
        native.clear([0; 3]);
        controls::aa_round_rect(
            &mut native,
            12.0,
            12.0,
            96.0,
            64.0,
            controls::spec::radius(role),
            [255; 3],
        );
        let mut skia = Pixmap::new(native.size_px().0, native.size_px().1).unwrap();
        skia.fill(Color::BLACK);
        controls_skia::fill_round_rect(
            &mut skia,
            scale as f32,
            12.0,
            12.0,
            96.0,
            64.0,
            controls::spec::radius(role),
            [255; 3],
            1.0,
        );
        for left in [false, true] {
            for top in [false, true] {
                let name = format!("{role}: left={left}, top={top}");
                let actual =
                    radius_from_corner_pixels(RECT, scale, 255.0, Some((left, top)), |x, y| {
                        sample(&native, x, y, 0)
                    });
                record(&mut records, &name, "native", scale, expected, actual);
                let actual =
                    radius_from_corner_pixels(RECT, scale, 255.0, Some((left, top)), |x, y| {
                        skia.pixel(x as u32, y as u32).unwrap().red()
                    });
                record(&mut records, &name, "skia", scale, expected, actual);
            }
        }
    }
    let mut font = FontCache::new(13.0);
    let theme = mono();
    let mut card = Renderer::new_scaled_f(128, 88, scale as f32);
    card.clear([0; 3]);
    Card::new(12, 12, 96, 64).draw(&mut card, &theme, &mut font);
    let mut panel = Renderer::new_scaled_f(128, 88, scale as f32);
    panel.clear([0; 3]);
    glass::glass_panel(&mut panel, &theme, 12, 12, 96, 64);
    let peak = sample(&panel, (60.0 * scale) as usize, (12.0 * scale) as usize, 0) as f64;
    for left in [false, true] {
        for top in [false, true] {
            record(
                &mut records,
                &format!("Card: left={left}, top={top}"),
                "native",
                scale,
                14.0,
                radius_from_corner_pixels(RECT, scale, 255.0, Some((left, top)), |x, y| {
                    sample(&card, x, y, 0)
                }),
            );
            record(
                &mut records,
                &format!("Glass card: left={left}, top={top}"),
                "native",
                scale,
                14.0,
                radius_from_corner_pixels(RECT, scale, peak, Some((left, top)), |x, y| {
                    sample(&panel, x, y, 0)
                }),
            );
        }
    }
    save(&records, "four-corner-radii.json");
}
