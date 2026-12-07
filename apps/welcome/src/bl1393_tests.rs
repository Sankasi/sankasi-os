use super::*;
use fontdue::{Font, FontSettings};
use sankasi_toolkit::render::rgb_to_u32;

/// Independent §14 reference: literal semibold glyphs, no shared role/cache or
/// text layout calls. This catches uppercase/tracking inherited from overline.
fn reference(theme: &Theme, step: usize, scale: f32) -> Renderer {
    let font = Font::from_bytes(
        &include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-SemiBold.ttf")[..],
        FontSettings::default(),
    )
    .unwrap();
    let label = format!("Step {} of 9", step + 1); // BL4185
    let width = label
        .chars()
        .map(|c| font.metrics(c, 13.0).advance_width) // BL4701: 13 px counter
        .sum::<f32>()
        .ceil() as i32;
    let total = 8 * (6 + 8) + 22 + 6 + width;
    let mut x = (480 - total) / 2;
    let mut out = Renderer::new_scaled_f(480, 48, scale);
    out.clear(theme.bg);
    for i in 0..9 {
        let (w, color) = if i == step {
            (22, theme.accent)
        } else if i < step {
            (6, theme_mix(theme.accent, theme.bg, 0.45))
        } else {
            (6, theme.token("border").unwrap())
        };
        sankasi_toolkit::controls::aa_round_rect(&mut out, x as f32, 17., w as f32, 6., 3., color); // BL4701: 16px line box centres markers at 12+5
        x += w;
        if i == step {
            let mut cursor = out.px(x + 6) as f32;
            // Logical top 12 plus rounded logical ascent: same physical pixel
            // contract as the native renderer, independently rasterised.
            let baseline =
                out.px(12 + font.horizontal_line_metrics(13.).unwrap().ascent.round() as i32);
            for c in label.chars() {
                let (m, alpha) = font.rasterize(c, 13. * scale);
                out.blit_glyph_px(
                    (cursor + m.xmin as f32).round() as i32,
                    baseline - m.ymin - m.height as i32,
                    m.width as u32,
                    m.height as u32,
                    &alpha,
                    theme.fg,
                );
                cursor += m.advance_width;
            }
            x += 6 + width;
        }
        x += 8;
    }
    out
}

pub(super) fn assert_progress_pixels() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 1.5, 2.] {
            for (index, step) in WelcomeStep::ALL.into_iter().enumerate() {
                // Warm the same-size overline cache first, then revisit it after
                // drawing the literal counter. Feature variants must not alias.
                let mut section_before = Renderer::new_scaled_f(480, 48, scale);
                section_before.clear(theme.bg);
                let mut overline = FontCache::for_role(sankasi_toolkit::typography::Role::Overline);
                sankasi_toolkit::text::draw_text_top(
                    &mut section_before,
                    &mut overline,
                    8,
                    12,
                    "step of flow",
                    theme.fg,
                );
                let mut actual = Renderer::new_scaled_f(480, 48, scale);
                actual.clear(theme.bg);
                draw_progress(&mut actual, &theme, step, 12);
                let mut section_after = Renderer::new_scaled_f(480, 48, scale);
                section_after.clear(theme.bg);
                sankasi_toolkit::text::draw_text_top(
                    &mut section_after,
                    &mut overline,
                    8,
                    12,
                    "step of flow",
                    theme.fg,
                );
                assert_eq!(
                    section_before.pixels(),
                    section_after.pixels(),
                    "counter must not alter overline case/tracking"
                );
                let expected = reference(&theme, index, scale);
                assert!(actual.pixels() == expected.pixels(),
                    "{step:?}, dark={}, scale={scale}: actual pixels must show literal Step {} of 9 in 13px Inter 600, 16px line and all nine markers", theme.dark, index + 1);
                let (w, h) = actual.size_px();
                let bg = rgb_to_u32(theme.bg);
                let ink: Vec<_> = actual
                    .pixels()
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| **p != bg)
                    .map(|(i, _)| (i as u32 % w, i as u32 / w))
                    .collect();
                let left = ink.iter().map(|p| p.0).min().unwrap();
                let right = ink.iter().map(|p| p.0).max().unwrap();
                assert!(
                    ((left + right) as f32 * 0.5 - w as f32 * 0.5).abs() <= 3. * scale,
                    "complete marker/label group stays centred: {left}..{right}, w={w}"
                );
                let min_y = ink.iter().map(|p| p.1).min().unwrap();
                let max_y = ink.iter().map(|p| p.1).max().unwrap();
                assert!(
                    min_y >= actual.px(12) as u32 && max_y < actual.px(28) as u32, // BL4701: 16px line box
                    "all actual ink stays within the 16px line box: {min_y}..{max_y}"
                );
                // Count actual marker runs, excluding the foreground glyph ink.
                let tones = [
                    theme.accent,
                    theme_mix(theme.accent, theme.bg, 0.45),
                    theme.token("border").unwrap(),
                ]
                .map(rgb_to_u32);
                let y = actual.px(20) as u32; // BL4701: marker band moved down 1 px with the 16px line box
                let mut runs = Vec::new();
                let mut start = None;
                for x in 0..=w {
                    let marker = x < w && tones.contains(&actual.pixels()[(y * w + x) as usize]);
                    if marker && start.is_none() {
                        start = Some(x);
                    }
                    if !marker {
                        if let Some(s) = start.take() {
                            runs.push(x - s);
                        }
                    }
                }
                assert_eq!(runs.len(), 9, "summary needs its own marker: {runs:?}");
                for (i, width) in runs.into_iter().enumerate() {
                    let expected = if i == index { 22. } else { 6. } * scale;
                    assert!(
                        (width as f32 - expected).abs() <= 2.,
                        "active marker follows the actual step, including summary"
                    );
                }
                println!("BL1393 {step:?} dark={} scale={scale}: group_x={left}..{right}, line_ink_y={min_y}..{max_y}, markers=9", theme.dark);
                if scale == 1. {
                    if let Some(dir) = std::env::var_os("BL1393_EVIDENCE_DIR") {
                        let dir = std::path::PathBuf::from(dir);
                        std::fs::create_dir_all(&dir).unwrap();
                        let bytes: Vec<_> = actual
                            .pixels()
                            .iter()
                            .flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8])
                            .collect();
                        image::save_buffer(
                            dir.join(format!(
                                "{}-{}.png",
                                if theme.dark { "dark" } else { "light" },
                                index + 1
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
}

#[test]
fn bl1393_real_progress_pixels_cover_every_step_and_summary() {
    assert_progress_pixels();
}
