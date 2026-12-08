//! Welcome body typography measured from the full production frame.
use super::*;
use fontdue::{Font, FontSettings};

fn render(state: &WelcomeState, theme: &Theme, scale: f32, legacy_size: f32) -> Renderer {
    let mut frame = Renderer::new_scaled_f(1024, 768, scale);
    state.draw(&mut frame, theme, &mut FontCache::new(legacy_size));
    frame
}

#[test]
fn bl1280_every_step_owns_body_metrics_despite_legacy_14px_callers() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 1.5, 2.] {
            let mut state = WelcomeState::new();
            state.animate = false;
            for step in WelcomeStep::ALL {
                state.step = step;
                let body = render(&state, &theme, scale, 13.);
                let legacy = render(&state, &theme, scale, 14.);
                assert!(
                    legacy.pixels() == body.pixels(),
                    "{step:?} dark={} scale={scale}: welcome body must not inherit caller size",
                    theme.dark
                );
            }
        }
    }
}

/// Independent bundled Inter reference: body-role outlines (13 px at the
/// BL4796 1.15x welcome body scale) and exactly the role line height between
/// baselines, without FontCache, typography roles or toolkit text layout.
#[test]
fn bl1280_real_multiline_body_matches_13px_inter_at_18px_line_spacing() {
    // BL4796: welcome body text draws at 1.15x of the Body role (13 px -> 14.95 px).
    const BODY_SCALE: f32 = 1.15;
    let face = Font::from_bytes(
        &include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-Regular.ttf")[..],
        FontSettings::default(),
    )
    .unwrap();
    let text = "Body Agyp";
    let layout = Layout::new(1024, 768);
    let (cx, cy, cw, _) = layout.content_rect();
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 1.5, 2.] {
            let mut state = WelcomeState::new();
            state.animate = false;
            state.languages = vec![LangEntry {
                name: String::new(),
                region: String::new(),
                locale: "en_GB.UTF-8".into(),
                kbd: 0,
            }];
            let mut expected = render(&state, &theme, scale, 14.);
            let blank = expected.pixels().to_vec();
            state.languages[0].name = format!("{text}\n{text}");
            let actual = render(&state, &theme, scale, 14.);
            let row = &state.items(WelcomeStep::Language, cw)[0];
            let x = row.x + 20;
            let top = row.y + 14;
            let origin_x = expected.px(cx) + expected.px(x);
            let baseline = expected.px(cy)
                + expected.px(
                    top + face
                        .horizontal_line_metrics(13. * BODY_SCALE)
                        .unwrap()
                        .ascent
                        .round() as i32,
                );
            for line in 0..2 {
                let y = (baseline as f32 + line as f32 * 18. * BODY_SCALE * scale).round() as i32;
                let mut cursor = origin_x as f32;
                for ch in text.chars() {
                    let (m, coverage) = face.rasterize(ch, 13. * BODY_SCALE * scale);
                    expected.blit_glyph_px(
                        (cursor + m.xmin as f32).round() as i32,
                        y - m.ymin - m.height as i32,
                        m.width as u32,
                        m.height as u32,
                        &coverage,
                        theme.fg,
                    );
                    cursor += m.advance_width;
                }
            }
            // Compare the actual body region, including the gap and descenders.
            // Other step elements (title, progress and footer) are outside it.
            let (w, _) = actual.size_px();
            let mut ink_rows = Vec::new();
            for y in actual.px(cy + top)..actual.px(cy + top + 36) {
                let mut ink = false;
                for x in origin_x..origin_x + actual.px(110) {
                    let i = (y as u32 * w + x as u32) as usize;
                    assert_eq!(
                        actual.pixels()[i],
                        expected.pixels()[i],
                        "dark={} scale={scale}: body glyph or baseline differs at {x},{y}",
                        theme.dark
                    );
                    if actual.pixels()[i] != blank[i] {
                        ink = true;
                    }
                }
                if ink {
                    ink_rows.push(y);
                }
            }
            let starts: Vec<_> = ink_rows
                .iter()
                .enumerate()
                .filter_map(|(i, &y)| (i == 0 || ink_rows[i - 1] + 1 != y).then_some(y))
                .collect();
            assert_eq!(
                starts.len(),
                2,
                "two separate real body lines must paint: {ink_rows:?}"
            );
            assert!(
                ((starts[1] - starts[0]) as f32 - 18. * BODY_SCALE * scale).abs() <= 0.5,
                "actual line ink starts must be the body role line at the welcome scale apart: {starts:?}"
            );
            if let Some(dir) = std::env::var_os("BL1280_EVIDENCE_DIR") {
                if scale == 1. {
                    let dir = std::path::PathBuf::from(dir);
                    std::fs::create_dir_all(&dir).unwrap();
                    let bytes: Vec<_> = actual
                        .pixels()
                        .iter()
                        .flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8])
                        .collect();
                    let (w, h) = actual.size_px();
                    image::save_buffer(
                        dir.join(format!(
                            "body-{}.png",
                            if theme.dark { "dark" } else { "light" }
                        )),
                        &bytes,
                        w,
                        h,
                        image::ColorType::Rgb8,
                    )
                    .unwrap();
                }
            }
        }
    }
}
