//! BL1372: glyphs, baseline spacing and the public renderer, not token-only assertions.
use super::*;
use crate::{
    render::Renderer,
    text::{draw_text_baseline, draw_text_top},
};
const SAMPLES: &[(&str, &str, f32)] = &[
    ("Devanagari", "हिन्दी क्षि", 1.15),
    ("Bengali", "বাংলা ভাষা", 1.15),
    ("Gurmukhi", "ਪੰਜਾਬੀ ਭਾਸ਼ਾ", 1.18),
    ("Gujarati", "ગુજરાતી ભાષા", 1.12),
    ("Odia", "ଓଡ଼ିଆ ଭାଷା", 1.18),
    ("Tamil", "தமிழ் மொழி", 1.18),
    ("Telugu", "తెలుగు భాష", 1.22),
    ("Kannada", "ಕನ್ನಡ ಭಾಷೆ", 1.22),
    ("Malayalam", "മലയാളം ഭാഷ", 1.20),
    ("Sinhala", "සිංහල භාෂාව", 1.18),
];
fn render(text: &str, size: f32, weight: u16, scale: f32) -> Renderer {
    let mut r = Renderer::new_scaled_f(700, 180, scale);
    r.clear([0; 3]);
    draw_text_top(
        &mut r,
        &mut FontCache::with_weight(size, weight),
        8,
        8,
        text,
        [255; 3],
    );
    r
}
fn ink(r: &Renderer) -> usize {
    r.pixels().iter().filter(|p| **p & 0xffffff != 0).count()
}
#[test]
fn bl1372_real_indic_glyphs_have_a_13px_floor_and_do_not_mutate_latin_captions() {
    for &(name, text, _) in SAMPLES {
        assert!(
            text_renderable(text),
            "{name} must have actual glyph coverage"
        );
        let f = FontCache::new(11.0);
        let layout = Layout::new(&f, text);
        assert!(
            layout.lines[0]
                .glyphs
                .iter()
                .all(|g| !matches!(g.source, Source::Indic(_, 0))),
            "{name} cannot render tofu"
        );
        for scale in [1.0, 1.25, 2.0] {
            let small = render(text, 9.0, 400, scale);
            let minimum = render(text, 13.0, 400, scale);
            assert!(ink(&small) > 50, "{name} must paint legible ink");
            assert_eq!(
                small.pixels(),
                minimum.pixels(),
                "{name}: requested 9px must render at 13px ({scale}x)"
            );
            assert!((f.measure(text) - FontCache::new(13.0).measure(text)).abs() < 0.001);
        }
    }
    let mut font = FontCache::new(11.0);
    let mut before = Renderer::new(700, 180);
    before.clear([0; 3]);
    draw_text_top(&mut before, &mut font, 8, 8, "Latin caption", [255; 3]);
    let mut scratch = Renderer::new(700, 180);
    draw_text_top(&mut scratch, &mut font, 8, 8, "தமிழ்", [255; 3]);
    let mut after = Renderer::new(700, 180);
    after.clear([0; 3]);
    draw_text_top(&mut after, &mut font, 8, 8, "Latin caption", [255; 3]);
    assert_eq!(before.pixels(), after.pixels());
    assert_ne!(
        before.pixels(),
        render("Latin caption", 13.0, 400, 1.0).pixels()
    );
}
#[test]
fn bl1372_rendered_line_pitch_uses_each_script_factor_and_largest_in_mixed_text() {
    let mixed = "हिन्दी తెలుగు தமிழ்";
    for (text, factor) in SAMPLES
        .iter()
        .map(|(_, text, factor)| (*text, *factor))
        .chain([(mixed, 1.22)])
    {
        for scale in [1.0_f32, 1.25, 2.0] {
            let single = render(text, 26.0, 400, scale);
            let double = render(&format!("{text}\n{text}"), 26.0, 400, scale);
            let (w, h) = single.size_px();
            let pixels: Vec<_> = single
                .pixels()
                .iter()
                .enumerate()
                .filter_map(|(i, &p)| {
                    (p & 0xffffff != 0).then_some((i as u32 % w, i as u32 / w, p))
                })
                .collect();
            assert!(pixels.len() > 100);
            let max_y = pixels.iter().map(|p| p.1).max().unwrap();
            let shifts: Vec<_> = (0..h - max_y)
                .filter(|dy| {
                    pixels
                        .iter()
                        .all(|&(x, y, p)| double.pixels()[((y + dy) * w + x) as usize] == p)
                })
                .collect();
            assert_eq!(
                shifts.len(),
                2,
                "two real glyph bands must be present: {text} at {scale}x"
            );
            let measured = shifts[1] as f32 / scale;
            // 26px text has the body token's 36px base line box, before script adjustment.
            assert!(
                (measured - 36.0 * factor).abs() <= 1.0 / scale,
                "{text}: painted baseline pitch {measured}, expected {}",
                36.0 * factor
            );
        }
    }
}
#[test]
fn bl1372_conjunct_pixels_match_upright_untracked_shaping_and_heavy_requests_are_capped() {
    let sample = "क्षि कर्म";
    for scale in [1.0_f32, 1.25, 2.0] {
        let mut actual = Renderer::new_scaled_f(400, 80, scale);
        actual.clear([0; 3]);
        let mut font = FontCache::new(20.0);
        let end = draw_text_baseline(&mut actual, &mut font, 8, 45, sample, [255; 3]);
        let bytes = include_bytes!("../../../fonts/indic/NotoSansDevanagari-Regular.ttf");
        let face = rustybuzz::Face::from_slice(bytes, 0).unwrap();
        assert!(!face.is_italic());
        let mut input = rustybuzz::UnicodeBuffer::new();
        input.push_str(sample);
        input.guess_segment_properties();
        let shaped = rustybuzz::shape(&face, &[], input);
        assert!(
            shaped.len() < sample.chars().count(),
            "real conjunct substitution must occur"
        );
        let raster = Font::from_bytes(bytes.as_slice(), FontSettings::default()).unwrap();
        let mut expected = Renderer::new_scaled_f(400, 80, scale);
        expected.clear([0; 3]);
        let units = 20.0 / face.units_per_em() as f32;
        let mut x = 0.0;
        for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            assert_ne!(info.glyph_id, 0);
            let (m, alpha) = raster.rasterize_indexed(info.glyph_id as u16, 20.0 * scale);
            let px = ((8.0 + x + pos.x_offset as f32 * units) * scale).round() as i32 + m.xmin;
            let py = ((45.0 - pos.y_offset as f32 * units) * scale).round() as i32
                - m.ymin
                - m.height as i32;
            expected.blit_glyph_px(px, py, m.width as u32, m.height as u32, &alpha, [255; 3]);
            x += pos.x_advance as f32 * units;
        }
        assert_eq!(
            end,
            8 + x.round() as i32,
            "no tracking added between shaped glyphs"
        );
        assert!(
            actual.pixels() == expected.pixels(),
            "conjuncts must be upright and untracked at {scale}x"
        );
    }
    for &(_, text, _) in SAMPLES {
        let cap = render(text, 20.0, 650, 1.0);
        assert_eq!(cap.pixels(), render(text, 20.0, 900, 1.0).pixels());
        let plan = Layout::new(&FontCache::with_weight(20.0, 900), text);
        for g in &plan.lines[0].glyphs {
            if let Source::Indic(script, _) = g.source {
                let (_, bytes) = super::face(script, plan.weight);
                let face = rustybuzz::Face::from_slice(bytes, 0).unwrap();
                assert!(!face.is_italic() && face.weight().to_number() <= 650);
            }
        }
    }
    assert!(ink(&render("हिन्दी", 20.0, 650, 1.0)) > ink(&render("हिन्दी", 20.0, 400, 1.0)));
}
#[test]
fn bl1372_headless_review_frames() {
    let dir = std::env::temp_dir().join("dev-bl1372");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, bg, fg) in [
        ("dark", [20, 22, 26], [242, 244, 247]),
        ("light", [250, 251, 253], [25, 29, 35]),
    ] {
        let mut frame = Renderer::new(900, 800);
        frame.clear(bg);
        draw_text_top(
            &mut frame,
            &mut FontCache::with_weight(20.0, 600),
            20,
            14,
            "Indic typography — shaped, upright, no tracking",
            fg,
        );
        for (i, &(label, text, _)) in SAMPLES.iter().enumerate() {
            let y = 60 + i as i32 * 70;
            draw_text_top(&mut frame, &mut FontCache::new(13.0), 20, y, label, fg);
            draw_text_top(
                &mut frame,
                &mut FontCache::new(9.0),
                180,
                y,
                &format!("{text}\n{text}"),
                fg,
            );
            draw_text_top(
                &mut frame,
                &mut FontCache::with_weight(22.0, 900),
                460,
                y,
                text,
                fg,
            );
        }
        let rgba: Vec<_> = frame
            .pixels()
            .iter()
            .flat_map(|p| {
                [
                    ((p >> 16) & 255) as u8,
                    ((p >> 8) & 255) as u8,
                    (p & 255) as u8,
                    255,
                ]
            })
            .collect();
        tiny_skia::Pixmap::from_vec(rgba, tiny_skia::IntSize::from_wh(900, 800).unwrap())
            .unwrap()
            .save_png(dir.join(format!("{name}.png")))
            .unwrap();
    }
}

#[test]
fn bl1372_uncovered_shared_symbols_keep_the_primary_glyph_in_mixed_text() {
    let primary = FontCache::new(20.0);
    let symbol = ['∞', '↔', '✓', '→']
        .into_iter()
        .find(|ch| {
            primary.has_primary_glyph(*ch)
                && face(IndicScript::Devanagari, 400).0.lookup_glyph_index(*ch) == 0
        })
        .expect("fixture includes a primary-only shared symbol");
    let mixed = format!("हिन्दी {symbol}");
    let mut font = FontCache::new(20.0);
    let mut actual = Renderer::new(400, 80);
    actual.clear([0; 3]);
    draw_text_baseline(&mut actual, &mut font, 8, 45, &mixed, [255; 3]);
    let plan = Layout::new(&font, &mixed);
    let glyph = plan.lines[0]
        .glyphs
        .iter()
        .find(|g| matches!(g.source, Source::Latin(ch) if ch==symbol))
        .unwrap();
    let mut reference = Renderer::new(400, 80);
    reference.clear([0; 3]);
    draw_text_baseline(
        &mut reference,
        &mut font,
        8 + glyph.x.round() as i32,
        45,
        &symbol.to_string(),
        [255; 3],
    );
    let points: Vec<_> = reference
        .pixels()
        .iter()
        .enumerate()
        .filter(|(_, p)| **p & 0xffffff != 0)
        .collect();
    assert!(points.len() > 10);
    assert!(
        points.iter().all(|(i, p)| actual.pixels()[*i] == **p),
        "mixed text must paint the original symbol glyph, not tofu"
    );
}

#[test]
fn bl1372_semantic_roles_keep_case_line_boxes_and_figures_without_indic_tracking() {
    use crate::typography::Role;
    for role in [Role::Overline, Role::Caption, Role::Headline, Role::Title3] {
        let mut font = FontCache::for_role(role);
        let sample = "abc हिन्दी";
        let mut actual = Renderer::new(500, 160);
        actual.clear([0; 3]);
        let end = draw_text_baseline(
            &mut actual,
            &mut font,
            8,
            45,
            &format!("{sample}\n{sample}"),
            [255; 3],
        );
        let expected_text = if role == Role::Overline {
            "ABC हिन्दी"
        } else {
            sample
        };
        let mut plain =
            FontCache::with_weight(role.size().max(13.0), role.weight()).with_literal_text();
        let mut reference = Renderer::new(500, 160);
        reference.clear([0; 3]);
        let expected_end =
            draw_text_baseline(&mut reference, &mut plain, 8, 45, expected_text, [255; 3]);
        assert_eq!(
            end, expected_end,
            "role tracking must be suppressed for an Indic paragraph"
        );
        let points: Vec<_> = reference
            .pixels()
            .iter()
            .enumerate()
            .filter_map(|(i, &p)| (p & 0xffffff != 0).then_some((i % 500, i / 500, p)))
            .collect();
        assert!(points.len() > 50);
        let max_y = points.iter().map(|p| p.1).max().unwrap();
        let shifts: Vec<_> = (0..160 - max_y)
            .filter(|dy| {
                points
                    .iter()
                    .all(|&(x, y, p)| actual.pixels()[(y + dy) * 500 + x] == p)
            })
            .collect();
        assert_eq!(
            shifts.len(),
            2,
            "both lines must preserve the role's case and upright glyphs"
        );
        let expected_pitch = role.line() * (13.0 / role.size()).max(1.0) * 1.15;
        assert!(
            (shifts[1] as f32 - expected_pitch).abs() <= 1.0,
            "{role:?} painted line pitch"
        );
    }
    let mut figure = FontCache::for_role(Role::Figure);
    let mut a = Renderer::new(700, 100);
    let mut b = Renderer::new(700, 100);
    a.clear([0; 3]);
    b.clear([0; 3]);
    let a_end = draw_text_baseline(&mut a, &mut figure, 8, 60, "हिन्दी 11:11", [255; 3]);
    let b_end = draw_text_baseline(&mut b, &mut figure, 8, 60, "हिन्दी 88:88", [255; 3]);
    assert_eq!(
        a_end, b_end,
        "mixed Indic text must retain the figure role's tabular advances"
    );
    assert!(
        a.pixels() != b.pixels(),
        "different numerals must paint different glyphs"
    );
}

#[test]
fn bl1372_disabled_opacity_applies_once_to_the_complete_conjunct_ink() {
    use crate::text::draw_text_baseline_opacity;
    for scale in [1.0_f32, 1.25, 2.0] {
        let mut font = FontCache::with_weight(20.0, 600);
        let mut enabled = Renderer::new_scaled_f(400, 80, scale);
        let mut disabled = Renderer::new_scaled_f(400, 80, scale);
        enabled.clear([20; 3]);
        disabled.clear([20; 3]);
        draw_text_baseline_opacity(
            &mut enabled,
            &mut font,
            8,
            45,
            "क्षि हिन्दी कर्म",
            [240; 3],
            1.0,
        );
        draw_text_baseline_opacity(
            &mut disabled,
            &mut font,
            8,
            45,
            "क्षि हिन्दी कर्म",
            [240; 3],
            0.4,
        );
        let mut ink = 0;
        for (&full, &dim) in enabled.pixels().iter().zip(disabled.pixels()) {
            for shift in [0, 8, 16] {
                let full = ((full >> shift) & 255) as f32;
                let dim = ((dim >> shift) & 255) as i32;
                assert_eq!(
                    dim,
                    (20.0 + (full - 20.0) * 0.4).round() as i32,
                    "complete label opacity at {scale}x"
                );
                if full > 20.0 {
                    ink += 1;
                }
            }
        }
        assert!(ink > 100, "must measure actual conjunct ink");
    }
}
