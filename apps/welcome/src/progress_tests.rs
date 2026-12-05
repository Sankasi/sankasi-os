use super::*;
use sankasi_toolkit::{render::rgb_to_u32, text::draw_text_top};

/// Compare actual glyph rasterization, rather than searching source strings or
/// accepting arbitrary non-background pixels elsewhere in the wizard.
#[test]
fn bl634_every_counter_is_11px_semibold_in_the_active_marker_line() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 2.0] {
            for step in WelcomeStep::ALL {
                let mut actual = Renderer::new_scaled_f(400, 60, scale);
                actual.clear(theme.bg);
                draw_progress(&mut actual, &theme, step, 20);
                // BL4185: the label is "Step N of M"
                let label = format!("Step {} of {}", step.index() + 1, WelcomeStep::COUNT);
                let mut font = FontCache::with_weight(11.0, 600).with_literal_text();
                let width = font.measure(&label).ceil() as u32 + 2;
                let mut expected = Renderer::new_scaled_f(width, 14, scale);
                expected.clear(theme.bg);
                draw_text_top(&mut expected, &mut font, 0, 0, &label, theme.fg);
                assert!(expected.pixels().iter().filter(|&&p| p != rgb_to_u32(theme.bg)).count() > 20,
                        "the reference label must contain real glyphs");
                let (aw, _) = actual.size_px();
                let (tw, th) = expected.size_px();
                let top = actual.px(20) as u32;
                let found = (0..aw - tw).find(|&x| (0..th).all(|y| {
                    let start = ((top + y) * aw + x) as usize;
                    actual.pixels()[start..start + tw as usize]
                        == expected.pixels()[(y * tw) as usize..((y + 1) * tw) as usize]
                }));
                assert!(found.is_some(), "{step:?}, dark={}, scale={scale}: exact 11/14 semibold label must be beside the marker", theme.dark);
                let x = found.unwrap();
                let accent = rgb_to_u32(theme.token("accent").unwrap());
                let cy = actual.px(27) as u32;
                let active_right = (0..aw).filter(|&px| actual.pixels()[(cy * aw + px) as usize] == accent).max().unwrap();
                let gap = (x as f32 - active_right as f32) / scale;
                assert!((4.0..=12.0).contains(&gap), "the label follows the active marker with a small gap: {gap}");
                let ink: Vec<_> = (0..th).flat_map(|y| (0..aw).map(move |x| (x, top + y)))
                    .filter(|&(x, y)| actual.pixels()[(y * aw + x) as usize] != rgb_to_u32(theme.bg)).collect();
                let left = ink.iter().map(|p| p.0).min().unwrap();
                let right = ink.iter().map(|p| p.0).max().unwrap();
                assert!(((left + right) as f32 / 2.0 - aw as f32 / 2.0).abs() / scale <= 3.0,
                        "progress stays centred as the active label moves between markers");
            }
        }
    }
}

#[test]
fn bl634_native_header_counter_is_independent_of_the_body_font() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 2.0] {
            let state = WelcomeState::new();
            let mut a = Renderer::new_scaled_f(1024, 768, scale);
            let mut b = Renderer::new_scaled_f(1024, 768, scale);
            state.draw(&mut a, &theme, &mut FontCache::new(13.0));
            state.draw(&mut b, &theme, &mut FontCache::new(15.0));
            let layout = Layout::new(1024, 768);
            let top = layout.progress_y(); // BL4430: the header geometry is Layout.s
            let (w, _) = a.size_px();
            let y0 = a.px(top) as usize;
            let y1 = a.px(top + 14) as usize;
            assert!(&a.pixels()[y0 * w as usize..y1 * w as usize]
                       == &b.pixels()[y0 * w as usize..y1 * w as usize],
                       "native counter must keep its 11/14 typography when body font changes");
            // Verify actual native text, including its weight, rather than
            // allowing an empty but font-independent header to satisfy this test.
            let label = format!("Step 1 of {}", WelcomeStep::COUNT); // BL4185
            let mut label_font = FontCache::with_weight(11.0, 600).with_literal_text();
            let label_w = label_font.measure(&label).ceil() as i32;
            let total = (WelcomeStep::COUNT as i32 - 1) * (6 + 8) + 22 + 6 + label_w;
            let label_x = (1024 - total) / 2 + 22 + 6;
            let mut mask = Renderer::new_scaled_f(label_w as u32 + 2, 14, scale);
            mask.clear([0; 3]);
            draw_text_top(&mut mask, &mut label_font, 0, 0, &label, [255; 3]);
            let (mw, mh) = mask.size_px();
            let mut measured = 0;
            for y in 0..mh {
                for x in 0..mw {
                    if (mask.pixels()[(y * mw + x) as usize] & 255) >= 250 {
                        let px = b.px(label_x) as u32 + x;
                        let py = b.px(top) as u32 + y;
                        let p = b.pixels()[(py * w + px) as usize];
                        let actual = [(p >> 16) as u8, (p >> 8) as u8, p as u8];
                        assert!(actual.iter().zip(theme.fg).all(|(a, f)| a.abs_diff(f) <= 6),
                                "native counter glyph must stay sharp and readable above the panel shadow: {actual:?}");
                        measured += 1;
                    }
                }
            }
            assert!(measured > 5, "measure actual semibold letter strokes");
            let bytes: Vec<u8> = b.pixels().iter().flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8]).collect();
            image::save_buffer(format!("/tmp/pc1-cx9-bl634-{}-{scale}.png", if theme.dark { "dark" } else { "light" }),
                               &bytes, b.size_px().0, b.size_px().1, image::ColorType::Rgb8).unwrap();
        }
    }
}
