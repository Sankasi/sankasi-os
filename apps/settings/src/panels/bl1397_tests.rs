//! BL1397: actual Wallpaper pane pixels, persisted picks and control separation.
use super::*;
use sankasi_toolkit::{
    render::rgb_to_u32,
    typography::{self, Role},
};

fn papers() -> Vec<wp::Entry> {
    ["sk-dusk-dark.png", "sk-dusk-light.png"]
        .into_iter()
        .map(|file| wp::Entry {
            file: file.into(),
            id: crate::system_info::wallpaper_stem(file),
            group: wp::Group::Sankasi,
            label: wp::pretty_label(file),
        })
        .collect()
}
fn frame(
    theme: &Theme,
    width: i32,
    height: u32,
    scale: f32,
    focus: usize,
    entries: &[wp::Entry],
    status: &str,
) -> (Renderer, Vec<hits::Hit>) {
    OUTPUTS.with(|o| {
        *o.borrow_mut() = (
            std::time::Instant::now(),
            vec!["eDP-1".into(), "HDMI-A-1".into()],
        )
    });
    let mut image = Renderer::new_scaled_f((width + 304) as u32, height, scale);
    image.clear(theme.bg);
    hits::clear();
    draw_content(
        &mut image,
        theme,
        &mut FontCache::new(13.),
        272,
        60,
        width as u32,
        focus,
        status,
        entries,
    );
    (image, hits::all())
}
fn tile<'a>(hits: &'a [hits::Hit], name: &str) -> &'a hits::Hit {
    hits.iter()
        .find(|h| matches!(&h.act,Act::Wallpaper(f) if f==name))
        .unwrap()
}
pub(super) fn expect_badge(image: &Renderer, theme: &Theme, hit: &hits::Hit) {
    let (x, y) = (hit.x + 4 + 6, hit.y + 4 + 6);
    // Independent full-word reference, not the badge painter: every glyph of
    // "In use", including the final 'e', must survive in the real pane.
    typography::with_role(Role::Caption, |font| {
        let h = (font.line_height().ceil() as i32 + 8).max(24);
        let text_y = y + (h - font.line_height().ceil() as i32) / 2;
        let accent = theme.token("accent").unwrap();
        let fg = sankasi_toolkit::text::body_text_color(theme.accent_fg, accent);
        let (w, ih) = image.size();
        let mut expected = Renderer::new_scaled_f(w, ih, image.scale_f());
        expected.clear(accent);
        draw_text(&mut expected, font, x + 32, text_y, "In use", fg);
        let mut mask = Renderer::new_scaled_f(w, ih, image.scale_f());
        mask.clear([0; 3]);
        draw_text(&mut mask, font, x + 32, text_y, "In use", [255; 3]);
        let mut ink = 0;
        for (i, p) in mask.pixels().iter().enumerate() {
            if p & 255 > 200 {
                assert_eq!(
                    image.pixels()[i],
                    expected.pixels()[i],
                    "complete In use label missing or clipped at pixel {i}"
                );
                ink += 1;
            }
        }
        assert!(ink > 20, "must measure actual glyph pixels");
        assert!(x + 32 + font.measure("In use").ceil() as i32 + 8 <= hit.x + 4 + CELL_W);
        assert!(
            y + h <= ih as i32,
            "applied badge must stay inside the viewport"
        );
    });
    let (pw, _) = image.size_px();
    let mut strokes = 0;
    for py in image.px(y + 4)..image.px(y + 20) {
        for px in image.px(x + 8)..image.px(x + 24) {
            strokes += usize::from(
                image.pixels()[py as usize * pw as usize + px as usize] == rgb_to_u32([255; 3]),
            );
        }
    }
    assert!(
        strokes >= 6,
        "applied state must paint check strokes, not just colour: scale={}, dark={}, strokes={strokes}", image.scale_f(), theme.dark
    );
}

#[test]
fn bl1397_applied_badge_renders_full_label_and_check_in_both_themes_and_scales() {
    let dir = fixture();
    let entries = papers();
    wp::set_target(None);
    wp::apply_pick(&None, &entries[0].file).unwrap();
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 2.] {
            for (width, height) in [(480, 1000), (596, 540), (596, 700), (900, 800)] {
                // Keyboard focus is on the other tile; it cannot change In use.
                let (image, hits) = frame(&theme, width, height, scale, 1, &entries, "");
                let applied = tile(&hits, &entries[0].file);
                // BL4618: a cell whose bottom (thumbnail + caption) passes the
                // footer clearance is not painted in this frame (the pane's
                // internal scroll brings it in); the badge probe needs pixels.
                let cell_h = if height as i32 - 60 - 16 < SHORT_BELOW { 44 } else { 80 };
                let footer = if crate::pane_reset::has_reset("Wallpaper") { crate::panels::links_ui::FOOTER_H } else { 0 };
                if applied.y + cell_h + 26 <= image.size().1 as i32 - footer - 32 {
                    expect_badge(&image, &theme, applied);
                }
                if width == 596 && height == 700 && scale == 1.0 {
                    let rgb: Vec<u8> = image
                        .pixels()
                        .iter()
                        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
                        .collect();
                    image::RgbImage::from_raw(image.size_px().0, image.size_px().1, rgb)
                        .unwrap()
                        .save(format!(
                            "/tmp/bl1397-wallpaper-{}.png",
                            if theme.dark { "dark" } else { "light" }
                        ))
                        .unwrap();
                }
                let other = tile(&hits, &entries[1].file);
                let (px, py) = (image.px(other.x + 4 + 10), image.px(other.y + 4 + 12));
                // BL9034: the tile may lie below the frame (the pane scrolls)
                if py as u32 >= image.size_px().1 { continue; }
                assert_ne!(
                    image.pixels()[(py as u32 * image.size_px().0 + px as u32) as usize],
                    rgb_to_u32(theme.accent),
                    "focus alone must not paint an applied badge"
                );
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn bl1397_rendered_badge_tracks_persisted_global_and_display_wallpapers() {
    let dir = fixture();
    let entries = papers();
    let theme = Theme::dark();
    wp::apply_pick(&None, &entries[0].file).unwrap();
    wp::apply_pick(&Some("HDMI-A-1".into()), &entries[1].file).unwrap();
    for (target, selected) in [(None, 0), (Some("HDMI-A-1".into()), 1), (None, 0)] {
        wp::set_target(target);
        let (image, hits) = frame(&theme, 596, 3000, 2., 1 - selected, &entries, ""); // BL9034: tall enough for the gallery below the columns
        expect_badge(&image, &theme, tile(&hits, &entries[selected].file));
    }
    wp::set_target(None);
    wp::apply_pick(&None, &entries[1].file).unwrap();
    let (image, hits) = frame(&theme, 596, 3000, 1., 0, &entries, ""); // BL9034
    expect_badge(&image, &theme, tile(&hits, &entries[1].file));
    assert!(crate::desktop_config::load()
        .wallpaper_per_output
        .is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn bl1397_add_photo_and_collection_tabs_have_painted_separate_rows() {
    let dir = fixture();
    let entries = wp::entries_in(
        &[dir.clone(), dir.join("backgrounds")],
        Some(&dir.join("backgrounds")),
    );
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 2.] {
            for width in [480, 596, 900] {
                for status in [
                    "",
                    "Added a photograph with a very long descriptive filename to your photos",
                ] {
                    let (image, hits) = frame(&theme, width, 1000, scale, 0, &entries, status);
                    let add = hits
                        .iter()
                        .find(|h| matches!(h.act, Act::WpAddPhoto))
                        .unwrap();
                    // BL9005 (BL5523): the 28 px ones are the gallery tabs (the collection column's entries are 36 px capsules)
                    let tabs: Vec<_> = hits
                        .iter()
                        .filter(|h| matches!(h.act, Act::WpSection(_)) && h.h == 28)
                        .collect();
                    assert_eq!(tabs.len(), 3);
                    assert!(tabs.iter().all(|h| h.y >= add.y + add.h + 24));
                    // BL9005 (BL5523): tabs may sit below the fold; the pane scrolls.
                    if tabs[0].y + add.h + 8 > 1000 { continue; }
                    // Measure the blank band in the actual output, beyond the
                    // status lines and above the collection control.
                    let bg = rgb_to_u32(theme.bg);
                    let pw = image.size_px().0;
                    for y in image.px(tabs[0].y - 12)..image.px(tabs[0].y - 4) {
                        for x in image.px(272)..image.px(272 + width) {
                            assert_eq!(
                                image.pixels()[(y as u32 * pw + x as u32) as usize],
                                bg,
                                "Add photo/status must not run into collection tabs"
                            );
                        }
                    }
                    let sample = |h: &hits::Hit| {
                        image.pixels()[(image.px(h.y + h.h / 2) as u32 * pw
                            + image.px(h.x + 8) as u32)
                            as usize]
                    };
                    assert_ne!(sample(add), bg, "real Add photo face must be visible");
                    assert_ne!(
                        sample(tabs[0]),
                        bg,
                        "real collection control must be visible"
                    );
                }
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
