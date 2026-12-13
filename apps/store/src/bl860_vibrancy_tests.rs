//! BL860: real Store frames must keep accessibility surfaces opaque.
use super::*;

#[test]
fn bl860_high_contrast_never_requests_translucent_sidebar_material() {
    for name in ["hc_dark", "hc_light"] {
        let theme = Theme::named(name);
        assert!(theme.hc);
        assert!(
            !theme.reduce_transparency,
            "exercise high contrast independently of the Reduce transparency flag"
        );
        assert!(
            !design::vibrancy_allowed(&theme),
            "{name}: high contrast must keep the sidebar opaque even without Reduce transparency"
        );
    }
}

#[test]
fn bl860_accessibility_sidebar_pixels_are_the_solid_surface_without_glass_lift() {
    for mut theme in [
        Theme::dark(),
        Theme::light(),
        Theme::named("hc_dark"),
        Theme::named("hc_light"),
    ] {
        theme.reduce_transparency = true;
        let state = StoreState::new_for_test();
        let mut renderer = Renderer::new(800, 600);
        draw_frame(&mut renderer, &theme, &mut FontCache::new(13.0), &state);
        let surface = theme.token("sidebar").unwrap_or(theme.bg);
        for y in [4, 400, 560] {
            assert_eq!(
                sankasi_toolkit::render::u32_to_rgb(renderer.pixels()[y * 800 + 5]),
                surface,
                "accessibility fallback must paint the actual flat sidebar surface, y={y}"
            );
        }
    }
}

#[test]
fn bl860_presented_alpha_matches_declared_regions_in_both_titlebar_modes() {
    let state = StoreState::new_for_test();
    for unified in [false, true] {
        browse_model::set_unified(unified);
        let title_h = if unified {
            ui_titlebar::TITLE_H as u32
        } else {
            0
        };
        for theme in [
            Theme::dark(),
            Theme::light(),
            Theme::named("hc_dark"),
            Theme::named("hc_light"),
        ] {
            for available in [false, true] {
                for scale in [1.0, 1.25, 2.0] {
                    let (w, h) = (800, 600);
                    let mut content = Renderer::new_scaled_f(w, h - title_h, scale);
                    let mut full = Renderer::new_scaled_f(w, h, scale);
                    let mut font = FontCache::new(13.0);
                    let regions = design::sidebar_vibrancy_regions(&theme, w, h);
                    let alpha = available && !regions.is_empty();
                    assert_eq!(alpha, available && !theme.hc,
                        "high contrast and absent protocol must select the opaque presentation path");
                    let output = if unified {
                        paint_for_presentation(
                            &mut full,
                            &mut |frame| {
                                draw_frame(&mut content, &theme, &mut font, &state);
                                compose(
                                    frame,
                                    &content,
                                    &theme,
                                    &mut font,
                                    &state,
                                    sankasi_toolkit::titlebar::Buttons::default(),
                                );
                            },
                            alpha,
                        )
                    } else {
                        paint_for_presentation(
                            &mut full,
                            &mut |frame| {
                                draw_frame(frame, &theme, &mut font, &state);
                            },
                            alpha,
                        )
                    };
                    if let Some(frame) = output {
                        assert_eq!(
                            regions,
                            vec![(0, 0, crate::browse_model::V3_SIDEBAR_W as u32, h, sankasi_toolkit::vibrancy::MATERIAL_CARD)], // BL9025: the sidebar is the card glass // BL5597 (newer): the v3 sidebar is 220 px wide
                            "declare the actual full logical surface height"
                        );
                        let (pw, ph) = full.size_px();
                        assert_eq!(frame.len(), (pw * ph) as usize);
                        let mut transparent = 0;
                        let mut opaque_sidebar = 0;
                        for y in 0..ph {
                            for x in 0..pw {
                                let a = frame[(y * pw + x) as usize] >> 24;
                                if a < 255 {
                                    transparent += 1;
                                    assert!((x as f32 + 0.5) / scale < crate::browse_model::V3_SIDEBAR_W as f32, // BL5597 (newer): the v3 sidebar is 220 px
                                        
                                        "unified={unified} scale={scale}: transparency escaped the declared sidebar at {x},{y}");
                                } else if (x as f32 + 0.5) / scale < crate::browse_model::V3_SIDEBAR_W as f32 {
                                    opaque_sidebar += 1;
                                }
                            }
                        }
                        assert!(
                            transparent > (1000.0 * scale * scale) as usize,
                            "the actual sidebar background must expose the material"
                        );
                        assert!(
                            opaque_sidebar > (1000.0 * scale * scale) as usize,
                            "sidebar controls, text and footer must retain actual opaque pixels"
                        );
                        let p = (full.px((title_h + 400) as i32) as u32 * pw + full.px(5) as u32)
                            as usize;
                        assert_eq!(frame[p] >> 24, 0, "bare background is fully transparent");
                        // BL5597/BL5515 (newer): the selected row is the v3 glass capsule (a tint over the sidebar material), visible but not opaque,
                        // its label in the primary ink
                        let nav_y = crate::browse_model::v3_nav_rows()[0].1 .1 as u32;
                        let p = (full.px((title_h + nav_y + 28) as i32) as u32 * pw + full.px(100) as u32)
                            as usize;
                        assert!(
                            frame[p] >> 24 > 0,
                            "the actual selected capsule is visible in the presented frame"
                        );
                        let text = theme.fg;
                        let mut opaque_glyphs = 0;
                        for y in full.px((title_h + nav_y) as i32)..full.px((title_h + nav_y + 36) as i32) {
                            for x in full.px(24)..full.px(190) {
                                let pixel = frame[(y as u32 * pw + x as u32) as usize];
                                opaque_glyphs += usize::from(
                                    pixel >> 24 == 255
                                        && sankasi_toolkit::render::u32_to_rgb(pixel) == text,
                                );
                            }
                        }
                        assert!(
                            opaque_glyphs > 20,
                            "the actual Discover label must retain opaque glyph pixels"
                        );
                        if unified && scale == 1.25 {
                            let name = if theme.dark { "dark" } else { "light" };
                            save_argb(&frame, (pw, ph), name);
                        }
                        let p = (full.px((h - 10) as i32) as u32 * pw + full.px(5) as u32) as usize;
                        assert_eq!(
                            frame[p] >> 24,
                            255,
                            "the footer remains opaque inside the declared region"
                        );
                    } else {
                        assert!(!alpha);
                        assert!(full.pixels().iter().any(|p| *p & 0x00ff_ffff != 0),
                            "the fallback must actually render the Store rather than leave an empty buffer");
                        if theme.hc {
                            let (pw, _) = full.size_px();
                            let p = (full.px((title_h + 400) as i32) as u32 * pw
                                + full.px(5) as u32) as usize;
                            assert_eq!(
                                sankasi_toolkit::render::u32_to_rgb(full.pixels()[p]),
                                theme.token("sidebar").unwrap_or(theme.bg)
                            );
                        }
                    }
                }
            }
        }
    }
    browse_model::set_unified(false);
    for size in [(0, 600), (800, 0), (120, 40)] {
        let regions = design::sidebar_vibrancy_regions(&Theme::dark(), size.0, size.1);
        assert!(
            regions.iter().all(|r| r.2 <= size.0 && r.3 <= size.1),
            "resizing cannot declare material outside the actual surface"
        );
    }
}

/// PNG stores straight RGBA, while Window::present_argb takes premultiplied ARGB.
fn save_argb(frame: &[u32], size: (u32, u32), name: &str) {
    let path = std::env::temp_dir().join(format!("bl860-dev-{name}-125.png"));
    let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), size.0, size.1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    let pixels: Vec<u8> = frame
        .iter()
        .flat_map(|&p| {
            let alpha = p >> 24;
            let channel = |shift: u32| {
                if alpha == 0 {
                    0
                } else {
                    ((((p >> shift) & 255) * 255 + alpha / 2) / alpha).min(255) as u8
                }
            };
            [channel(16), channel(8), channel(0), alpha as u8]
        })
        .collect();
    writer.write_image_data(&pixels).unwrap();
}
