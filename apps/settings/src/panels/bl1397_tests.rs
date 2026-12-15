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
    // BL9400 superseded the old accent "In use" pill: the applied wallpaper now
    // carries a white disc plus an accent check-box with a white check mark at
    // the tile's top-left (and a white rim). Probe that shipped indicator.
    let (cx, cy) = (hit.x + 4, hit.y + 4);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let (pw, _) = image.size_px();
    let k = image.scale_f();
    let at = |lx: i32, ly: i32| -> [u8; 3] {
        let px = image.px(cx + lx) as usize;
        let py = image.px(cy + ly) as usize;
        sankasi_toolkit::render::u32_to_rgb(image.pixels()[py * pw as usize + px])
    };
    let near = |p: [u8; 3], q: [u8; 3], tol: i32| {
        (0..3).all(|i| (p[i] as i32 - q[i] as i32).abs() <= tol)
    };
    // The accent check-box face (20 px at +8) must be present.
    let mut face = 0;
    let mut strokes = 0;
    let mut disc = 0;
    for ly in 6..28 {
        for lx in 6..28 {
            let p = at(lx, ly);
            if near(p, accent, 24) { face += 1; }
            if near(p, [255; 3], 12) {
                if lx >= 8 && ly >= 8 { strokes += 1; } else { disc += 1; }
            }
        }
    }
    assert!(face > 100, "applied check-box face must paint: scale={}, dark={}, face={face}", k, theme.dark);
    assert!(strokes >= 6, "applied state must paint white check strokes, not just colour: scale={}, dark={}, strokes={strokes}", k, theme.dark);
    assert!(disc >= 8, "applied white disc rim must paint: disc={disc}");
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
                    // BL5300 (loop #40): two-column panes put the gallery tabs in the
                    // left column and Add photo in the right controls column (horizontal
                    // separation); a stacked narrow pane keeps the gallery below the
                    // controls (vertical separation).
                    if width >= 640 {
                        assert!(tabs.iter().all(|h| h.x + h.w <= add.x || add.x + add.w <= h.x),
                            "tabs and Add photo must not share a column at width={width}");
                    } else {
                        assert!(tabs.iter().all(|h| h.y >= add.y + add.h + 12));
                    }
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
                    // BL5300: the controls column can run below the fold (the pane
                    // scrolls); only probe faces that are inside this frame.
                    if add.y + add.h <= 1000 {
                        assert_ne!(sample(add), bg, "real Add photo face must be visible");
                    }
                    if tabs[0].y + tabs[0].h <= 1000 {
                        assert_ne!(
                            sample(tabs[0]),
                            bg,
                            "real collection control must be visible"
                        );
                    }
                }
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
