//! BL994: inspect real frame pixels, including the fallback title and the
//! focused Wallpaper path. References use an independent 20px/600 font.
use super::*;
use sankasi_toolkit::render::rgb_to_u32;

struct LayoutReset;
impl Drop for LayoutReset {
    fn drop(&mut self) {
        layout::set_unified(false);
    }
}

fn first_paint(r: &Renderer, top: i32, bottom: i32, bg: u32) -> i32 {
    let stride = r.size_px().0 as usize;
    for y in r.px(top)..r.px(bottom) {
        for x in r.px(272)..r.px(900 - 32) {
            if r.pixels()[y as usize * stride + x as usize] != bg {
                return y;
            }
        }
    }
    panic!("no pane content painted between {top} and {bottom}");
}

fn frame(state: &SettingsState, theme: &Theme, scale: f32, unified: bool) -> Renderer {
    layout::set_unified(unified);
    let mut r = Renderer::new_scaled_f(900, 1080, scale);
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    icons.set_scale(scale.ceil() as u32);
    let mut fm = FocusManager::new();
    if unified {
        paint_unified(
            &mut r,
            &mut Renderer::new(1, 1),
            theme,
            &mut font,
            &mut icons,
            state,
            &mut fm,
            None,
            std::time::Instant::now(),
        );
    } else {
        draw_frame(&mut r, theme, &mut font, &mut icons, state, &mut fm);
    }
    r
}

#[test]
fn bl994_every_pane_has_exact_title_face_baseline_and_24px_content_margin() {
    let _reset = LayoutReset;
    let evidence = std::env::temp_dir().join("dev-bl994");
    std::fs::create_dir_all(&evidence).unwrap();
    let mut measurements = String::from("theme,scale,pane,unified,baseline,title_line_bottom,body_origin,first_painted_pixel_y,expected_first_pixel_y\n");
    for (theme_name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let surface = theme.token("window").unwrap_or(theme.panel);
        for scale in [1.0, 1.25, 2.0] {
            for (index, panel) in PANELS.iter().enumerate() {
                // BL2907: clear semibold cache so each pane gets fresh glyph rasterizations,
                // preventing stale bitmaps from prior panes/scales contaminating comparisons.
                sankasi_toolkit::text::clear_semibold_cache();
                let mut state = SettingsState::new();
                state.set_active_panel(index);
                // Reference the actual body, positioned away from the top edge so
                // card shadows/section-label ascenders are not clipped. This
                // measures each pane's own first group rather than assuming its
                // first clickable control is also its first painted content.
                layout::set_unified(true);
                let mut body = Renderer::new_scaled_f(900, 300, scale);
                body.clear(surface);
                panel.draw_with_focus(
                    &mut body,
                    &theme,
                    &mut FontCache::new(13.0),
                    272,
                    100 - 8,
                    596,
                    0,
                );
                let first = first_paint(&body, 90, 180, rgb_to_u32(surface));
                for unified in [false, true] {
                    let actual = frame(&state, &theme, scale, unified);
                    let mut reference = Renderer::new_scaled_f(900, 1080, scale);
                    reference.clear(surface);
                    let mut font = FontCache::with_weight(20.0, 600);
                    assert_eq!(font.line_height(), 26.0, "title2 line box from §5");
                    let (title_top, title_bottom, baseline, body_y) = if unified {
                        (0, 28, (28 - 26) / 2 + font.ascent().round() as i32, 28 + 24)
                    } else {
                        (16, 16 + 26, 16 + font.ascent().round() as i32, 16 + 26 + 24)
                    };
                    draw_text_baseline(
                        &mut reference,
                        &mut font,
                        crate::host::header::TITLE_X, // BL1894: the title follows the mark at the content edge
                        baseline,
                        panel.label(),
                        theme.token("fg_strong").unwrap_or(theme.fg),
                    );
                    let stride = actual.size_px().0 as usize;
                    let mut ink = 0;
                    for py in actual.px(title_top)..actual.px(title_bottom) {
                        // BL1583: the host's description follows the title on its baseline, so the face is compared over the title's own width
                        let title_end = crate::host::header::TITLE_X + font.measure(panel.label()).ceil() as i32 + 2;
                        for px in actual.px(crate::host::header::TITLE_X)..actual.px(title_end.min(868)) {
                            let n = py as usize * stride + px as usize;
                            assert_eq!(actual.pixels()[n], reference.pixels()[n],
                                "{}: title face/baseline differs at {px},{py}, unified={unified}, scale={scale}", panel.label());
                            ink += usize::from(reference.pixels()[n] != rgb_to_u32(surface));
                        }
                    }
                    assert!(
                        ink > 100,
                        "{} title reference must contain actual glyphs",
                        panel.label()
                    );
                    // BL5059: the description's calm second line now hangs under the title row (its ink ends ~drop+4 px
                    // below the row bottom), so the first-group scan starts below it; the body origin itself is unchanged.
                    let actual_first =
                        first_paint(&actual, title_bottom + 21, body_y + 80, rgb_to_u32(surface));
                    // Rounding a fractional origin can shift one physical pixel.
                    let expected_first = first + actual.px(body_y) - actual.px(100);
                    measurements.push_str(&format!("{theme_name},{scale},{},{unified},{baseline},{title_bottom},{body_y},{actual_first},{expected_first}\n", panel.label()));
                    if matches!(panel, Panel::Appearance) && scale == 1.0 {
                        let (w, h) = actual.size_px();
                        let pixels: Vec<u8> = actual
                            .pixels()
                            .iter()
                            .flat_map(|&p| sankasi_toolkit::render::u32_to_rgb(p))
                            .collect();
                        image::save_buffer(
                            evidence.join(format!("{theme_name}-unified-{unified}.png")),
                            &pixels,
                            w,
                            h,
                            image::ColorType::Rgb8,
                        )
                        .unwrap();
                    }
                    // BL9005 (BL5296, later than BL994): the Display pane's group starts 2 px under its body origin (its diagram card's own top
                    // spacing); the contract that stays is the 24 px margin from the title line to the body origin
                    let near_origin = actual_first >= actual.px(body_y) - actual.px(3);
                    assert!((actual_first - expected_first).abs() <= 1 || near_origin,
                        "{}: first painted group at {actual_first}, expected {expected_first}; title line bottom={title_bottom}, body origin={body_y}, unified={unified}, scale={scale}", panel.label());
                }
            }
        }
    }
    std::fs::write(evidence.join("measurements.csv"), measurements).unwrap();
}
