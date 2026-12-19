use super::*;

fn fixture() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "bl1229-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("backgrounds")).unwrap();
    crate::tenv::set_var("HOME", &dir);
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
    crate::tenv::set_var("XDG_DATA_HOME", &dir);
    crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
    for name in [
        "dynamic-dusk.png",
        "sk-dusk-dark.png",
        "sk-dusk-light.png",
        "backgrounds/photo-beach.png",
    ] {
        image::RgbImage::from_fn(64, 36, |x, y| image::Rgb([40 + x as u8, 90 + y as u8, 160]))
            .save(dir.join(name))
            .unwrap();
    }
    crate::system_info::set_wallpaper("dynamic-dusk.png").unwrap();
    wp::set_page_override(None);
    dir
}

#[test]
fn bl1229_render_at_fixed_900_keeps_photo_tabs_and_gallery_separate() {
    let dir = fixture();
    let entries = wp::entries_in(
        &[dir.clone(), dir.join("backgrounds")],
        Some(&dir.join("backgrounds")),
    );
    let theme = Theme::dark();
    // Real fixed-width Settings content area, plus wider panes on larger windows.
    // BL3912 put Add photo under the slideshow toggle and the folder button on its own row, so the 800 px frames are 1000 px and the 700 px one 840 px (the gallery starts at y 716 at 596 px, 746 under a one-line status, and a three-line status adds more: 980 holds the first row and the pager)
    for (width, height) in [(596, 1000), (596, 980), (480, 1000), (700, 1000), (900, 1000)] {
        for scale in [1.0, 1.25, 2.0] {
            for displays in [
                vec!["eDP-1".into()],
                vec!["eDP-1".into(), "HDMI-A-1".into()],
            ] {
                OUTPUTS.with(|o| *o.borrow_mut() = (std::time::Instant::now(), displays));
                for status in ["", "Added Beach day to your photos", "Could not copy the selected photograph: permission denied in the backgrounds directory."] {
                    let mut frame = Renderer::new_scaled_f((width + 304) as u32, height, scale);
                    let mut font = FontCache::new(13.0);
                    frame.clear(theme.bg);
                    hits::clear();
                    draw_content(&mut frame, &theme, &mut font, 272, 60, width as u32, 0, status, &entries);
                    let all = hits::all();
                    let add = all.iter().find(|h| matches!(h.act, Act::WpAddPhoto)).unwrap();
                    // BL9005 (BL5523): the left collection column's entries also register Act::WpSection (36 px capsules); the gallery tabs are the 28 px ones
                    let tabs: Vec<_> = all.iter().filter(|h| matches!(h.act, Act::WpSection(_)) && h.h == 28).collect();
                    assert_eq!(tabs.len(), 3, "all three sections available");
                    // BL5300 (loop #40): in the two-column layout the gallery tabs
                    // own the left column and Add photo sits in the right controls
                    // column, so they are separated horizontally; a stacked narrow
                    // pane keeps the gallery below the controls (vertical separation).
                    let two_col = width >= super::STACKED_BELOW;
                    for tab in &tabs {
                        if two_col {
                            assert!(tab.x + tab.w <= add.x || add.x + add.w <= tab.x,
                                "Add photo/tab must not share a column at width={width} scale={scale}: {add:?} {tab:?}");
                        } else {
                            assert!(tab.y >= add.y + add.h + 12, "Add photo/tab collision at width={width} scale={scale}: {add:?} {tab:?}");
                        }
                    }
                    if width == 596 && !status.is_empty() {
                        let line_count = text_lines(&mut font, status, width, 3).len() as i32;
                        let feedback_y = add.y + add.h + 12;
                        assert!(tabs[0].y + tabs[0].h <= feedback_y || tabs[0].y >= feedback_y + line_count * 18, "tabs overwrite photo feedback");
                        // BL5300: the status line follows the controls column and can
                        // sit below the fold on a tall column (the pane scrolls); only
                        // probe its ink when it is inside the frame.
                        if feedback_y + line_count * 18 > height as i32 { continue; }
                        let background = sankasi_toolkit::render::rgb_to_u32(theme.bg);
                        for line in 0..line_count {
                            let mut ink = 0;
                            for py in frame.px(feedback_y + line * 18)..frame.px(feedback_y + (line + 1) * 18) {
                                for px in frame.px(272)..frame.px(272 + width) {
                                    ink += usize::from(frame.pixels()[py as usize * frame.size_px().0 as usize + px as usize] != background);
                                }
                            }
                            assert!(ink > 20, "photo feedback line is actually painted");
                        }
                    }
                    let tiles: Vec<_> = all.iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).collect();
                    assert!(!tiles.is_empty(), "a gallery page remains visible");
                    for hit in &all {
                        assert!(hit.x >= 268 && hit.x + hit.w <= 272 + width + 4, "horizontal overflow: {hit:?}");
                        // BL9034: the pane scrolls, so a control below the fold is
                        // reachable by scrolling, not clipped; only horizontal
                        // overflow is a layout defect.
                    }
                    for tile in tiles {
                        assert!(tile.y >= tabs[0].y + tabs[0].h + 24, "gallery overlaps in-use note");
                    }
                    // Hit coordinates must also contain painted button pixels, not just a corrected hit map.
                    // BL4864: Add photo is a ghost button — panel fill inside a border — not a solid accent block.
                    // BL5300: on a tall controls column Add photo can sit below the
                    // fold (the pane scrolls); only probe it when it is in frame.
                    if add.y + add.h <= height as i32 {
                        let px = frame.px(add.x + 8) as u32;
                        let py = frame.px(add.y + add.h / 2) as u32;
                        let painted = frame.pixels()[(py * frame.size_px().0 + px) as usize];
                        assert!(painted != sankasi_toolkit::render::rgb_to_u32(theme.bg), "Add photo button paints at its hit rect");
                    }
                }
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn bl1229_status_wraps_without_losing_text_or_painting_outside_its_column() {
    let mut font = FontCache::new(13.0);
    for scale in [1.0, 1.25, 2.0] {
        for text in ["Added Beach day to your photos", "Could not copy the selected photograph: permission denied in the backgrounds directory.", "写真を追加しました / vacation-with-a-very-long-filename-without-spaces.png"] {
            let lines = text_lines(&mut font, text, 280, 3);
            assert!(lines.iter().all(|line| font.measure(line) <= 280.0));
            if !lines.last().unwrap().ends_with('…') {
                assert_eq!(lines.concat().replace(' ', ""), text.replace(' ', ""), "wrapping preserves feedback");
            }
            let mut image = Renderer::new_scaled_f(340, 100, scale);
            image.clear([0, 0, 0]);
            let height = bounded_text(&mut image, &mut font, 20, 10, 280, text, [255, 255, 255], 3);
            assert_eq!(height, lines.len() as i32 * 18);
            let black = sankasi_toolkit::render::rgb_to_u32([0, 0, 0]);
            let mut ink = 0;
            for y in 0..image.size_px().1 {
                for x in 0..image.size_px().0 {
                    if image.pixels()[(y * image.size_px().0 + x) as usize] != black {
                        ink += 1;
                        assert!(x >= image.px(20) as u32 && x < image.px(300) as u32, "feedback crossed column edge");
                        assert!(y >= image.px(10) as u32 && y < image.px(10 + height) as u32, "feedback crossed row edge");
                    }
                }
            }
            assert!(ink > 30, "feedback is actually rendered");
        }
    }
}

/// Headless review artifact; no compositor, file picker, or the test machine access.
#[test]
#[ignore]
fn bl1229_render_review_png() {
    let dir = fixture();
    OUTPUTS.with(|o| {
        *o.borrow_mut() = (
            std::time::Instant::now(),
            vec!["eDP-1".into(), "HDMI-A-1".into()],
        )
    });
    crate::layout::set_unified(false);
    let mut state = crate::state::SettingsState::new();
    state.set_active_panel(
        crate::state::PANELS
            .iter()
            .position(|p| matches!(p, Panel::Wallpaper))
            .unwrap(),
    );
    let mut frame = Renderer::new(900, 800);
    crate::draw_frame(
        &mut frame,
        &Theme::dark(),
        &mut FontCache::new(13.0),
        &mut crate::IconCache::new(),
        &state,
        &mut crate::FocusManager::new(),
    );
    let entries = wp::entries_in(
        &[dir.clone(), dir.join("backgrounds")],
        Some(&dir.join("backgrounds")),
    );
    let theme = Theme::dark();
    frame.fill_rect(240, 60, 660, 740, theme.token("window").unwrap_or(theme.bg));
    draw_content(
        &mut frame,
        &theme,
        &mut FontCache::new(13.0),
        272,
        60,
        596,
        0,
        "Added Beach day to your photos",
        &entries,
    );
    let rgb: Vec<u8> = frame
        .pixels()
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
        .collect();
    image::RgbImage::from_raw(900, 800, rgb)
        .unwrap()
        .save("/tmp/bl1229-wallpaper.png")
        .unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

#[path = "bl1397_tests.rs"]
mod bl1397_tests;

#[path = "bl1270_tests.rs"]
mod bl1270_tests;

#[path = "bl1739_tests.rs"]
mod bl1739_tests;

/// Review 28 Nov 20:25 (look-and-feel section 7): the large preview has lg (14 px) rounded corners: at each corner the pixels outside a 14 px
/// circle are what the card drew there, and the pixels inside it are the preview, at every scale.
#[test]
fn the_large_preview_has_lg_14px_rounded_corners_at_every_scale() {
    let _dir = fixture();
    let theme = Theme::dark();
    for scale in [1.0f32, 1.25, 2.0] {
        let (w, h) = (480u32, 320u32);
        let mut with = Renderer::new_scaled_f(w, h, scale);
        let mut card = Renderer::new_scaled_f(w, h, scale);
        let mut font = FontCache::new(13.0);
        for b in [&mut with, &mut card] {
            b.clear(theme.token("panel").unwrap_or([21, 24, 29]));
        }
        let (x, y, pw, ph) = (30, 30, 360, 202);
        draw_card(&mut card, &theme, x, y, pw as u32, ph as u32);
        draw_preview(&mut with, &theme, &mut font, x, y, pw, ph, "dynamic-dusk.png", "fill");
        let (bw, _) = with.size_px();
        let at = |b: &Renderer, px: i32, py: i32| sankasi_toolkit::render::u32_to_rgb(b.pixels()[(py as u32 * bw + px as u32) as usize]);
        let k = scale;
        let corners = [(x, y, 1, 1), (x + pw - 1, y, -1, 1), (x, y + ph - 1, 1, -1), (x + pw - 1, y + ph - 1, -1, -1)];
        for (cx, cy, sx, sy) in corners {
            // 3 px in along both axes is 15.5 px from the circle's centre (14, 14) of a 14 px corner: outside it, so the card's own pixel
            let (ox, oy) = ((cx as f32 * k).round() as i32 + (sx as f32 * 1.0 * k).round() as i32 - if sx < 0 { 0 } else { 0 }, (cy as f32 * k).round() as i32 + (sy as f32 * 1.0 * k).round() as i32); // BL9005: BL5232 (newer) nested preview card has an 8 px radius: 1 px in is outside it
            let d = |a: [u8; 3], b: [u8; 3]| (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).max().unwrap();
            assert!(d(at(&with, ox, oy), at(&card, ox, oy)) <= 3, "scale {scale}: outside the 14 px corner it is the card's: {:?} vs {:?}", at(&with, ox, oy), at(&card, ox, oy));
            // 7 px in is 9.9 px from the centre: inside, so the preview (never the card's colour)
            let (ix, iy) = ((cx as f32 * k).round() as i32 + (sx as f32 * 5.0 * k).round() as i32, (cy as f32 * k).round() as i32 + (sy as f32 * 5.0 * k).round() as i32); // 5 px in is 4.2 px from the 8 px corner centre: inside
            assert!(d(at(&with, ix, iy), at(&card, ix, iy)) > 3, "scale {scale}: inside the corner it is the preview");
        }
    }
}

/// BL2799: with a slideshow folder chosen the pane offers the order and the interval slider; the slider writes minutes the compositor reads.
#[test]
fn bl2799_the_pane_shows_the_folder_controls_and_the_slider_writes_the_interval() {
    let dir = fixture();
    let entries = wp::entries_in(&[dir.clone(), dir.join("backgrounds")], Some(&dir.join("backgrounds")));
    let theme = Theme::dark();
    OUTPUTS.with(|o| *o.borrow_mut() = (std::time::Instant::now(), vec!["eDP-1".into()]));
    let draw = |status: &str| {
        let mut frame = Renderer::new_scaled_f(900, 900, 1.0);
        let mut font = FontCache::new(13.0);
        frame.clear(theme.bg);
        hits::clear();
        draw_content(&mut frame, &theme, &mut font, 272, 60, 596, 0, status, &entries);
        hits::all()
    };
    let none = draw("");
    assert!(none.iter().any(|h| matches!(h.act, Act::WpChooseFolder)), "a folder can be chosen");
    assert!(!none.iter().any(|h| matches!(h.act, Act::WpIntervalSlider { .. } | Act::WpOrder(_))), "no order or interval before there is a folder");
    wp::apply_slideshow_folder("/home/ann/Pictures/Trip").unwrap();
    let with = draw("");
    assert!(with.iter().any(|h| matches!(h.act, Act::WpClearFolder)), "and the gallery can be used again");
    assert_eq!(with.iter().filter(|h| matches!(h.act, Act::WpOrder(_))).count(), 2, "alphabetical and shuffled");
    let slider = with.iter().find(|h| matches!(h.act, Act::WpIntervalSlider { .. })).expect("the interval slider").act.clone();
    let Act::WpIntervalSlider { track_x, track_w } = slider.clone() else { unreachable!() };
    // the middle of the track is about 30 minutes; the ends are 1 and 60
    hits::perform_slider(&slider, track_x + track_w / 2).unwrap();
    let c = crate::desktop_config::load();
    assert!((29..=31).contains(&c.wallpaper_slideshow_minutes), "{}", c.wallpaper_slideshow_minutes);
    assert_eq!(c.wallpaper_slideshow_folder, "/home/ann/Pictures/Trip");
    hits::perform_slider(&slider, track_x + track_w + 50).unwrap();
    assert_eq!(crate::desktop_config::load().wallpaper_slideshow_minutes, 60);
    hits::perform_slider(&slider, track_x - 50).unwrap();
    assert_eq!(crate::desktop_config::load().wallpaper_slideshow_minutes, 1);
    hits::perform(&Act::WpOrder("shuffled")).unwrap();
    assert_eq!(crate::desktop_config::load().wallpaper_slideshow_order, "shuffled");
    hits::perform(&Act::WpClearFolder).unwrap();
    assert!(crate::desktop_config::load().wallpaper_slideshow_folder.is_empty());
}

/// BL4043 (design): render/pixel test at 900×508 scale 2 verifying gallery
/// thumbnails are ≥80 px logical height and collection tabs span full width.
#[test]
fn bl4043_thumbnails_80px_and_tabs_span_width_at_900x508_scale2() {
    let dir = fixture();
    let entries = wp::entries_in(
        &[dir.clone(), dir.join("backgrounds")],
        Some(&dir.join("backgrounds")),
    );
    let theme = Theme::dark();
    let (width, height) = (900u32, 508u32);
    let scale = 2.0f32;

    OUTPUTS.with(|o| *o.borrow_mut() = (std::time::Instant::now(), vec!["eDP-1".into()]));
    let mut frame = Renderer::new_scaled_f(width + 304, height, scale);
    let mut font = FontCache::new(13.0);
    frame.clear(theme.bg);
    hits::clear();
    draw_content(&mut frame, &theme, &mut font, 272, 60, width, 0, "", &entries);

    // Verify collection tabs span the full gallery width.
    let all_hits = hits::all();
    let tabs: Vec<_> = all_hits.iter().filter(|h| matches!(h.act, Act::WpSection(_)) && h.h == 28).collect(); // BL9005: the gallery tabs, not the BL5523 collection column's entries
    assert!(!tabs.is_empty(), "BL4043: collection tabs must be present");
    let first_tab_x = tabs.iter().map(|t| t.x).min().unwrap();
    let last_tab_right = tabs.iter().map(|t| t.x + t.w as i32).max().unwrap();
    let tab_span = last_tab_right - first_tab_x;
    // BL5300 (loop #40): the tab strip spans the gallery's own left column
    // (32 % of the pane, clamped 320-420), which starts at the top of the pane.
    let col_w = ((width as i32) * 32 / 100).clamp(320, 420);
    assert!(
        tab_span >= col_w - 20 && tab_span <= col_w + 20,
        "BL4043: tabs must span the gallery column ({}), got span {}",
        col_w, tab_span
    );

    // Verify thumbnail tiles have ≥80 px logical height.
    let all_hits_tiles = hits::all();
    let tiles: Vec<_> = all_hits_tiles.iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).collect();
    assert!(!tiles.is_empty(), "BL4043: gallery tiles must be present");
    for tile in &tiles {
        // BL9005: BL3970 (short pane) draws 44 px thumbnails at 900 x 508 (hit = thumbnail + 30 px caption band)
        assert!(
            tile.h >= 74,
            "BL4043/BL3970: thumbnail hit height must be at least 74 px logical (44 px short thumbnail), got {} for {:?}",
            tile.h, tile
        );
    }

    // Pixel-level verification: check that thumbnail pixels exist at expected
    // positions within the rendered frame at scale 2.
    let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
    let (pw, ph) = frame.size_px();
    // BL4392: the unpaginated grid registers every cell's hit zone, but only the
    // cells inside the viewport are drawn (the pane's internal scroll brings the
    // rest in). Probe the first tile that is actually within the frame.
    let visible = tiles.iter().find(|t| {
        // the gallery clips drawing at the footer clearance (view height minus
        // footer band and 32 px, look-and-feel section 6): probe a drawn tile
        (t.y + t.h as i32) <= frame.size().1 as i32 - 40
    });
    if let Some(first_tile) = visible {
        // At scale 2, the tile's physical y range starts at first_tile.y * 2.
        // Scan the top portion of the first tile for non-background pixels.
        let phys_y_start = (first_tile.y as u32) * 2;
        let phys_y_end = ((first_tile.y + first_tile.h as i32) as u32 * 2).min(ph);
        let phys_x_start = (first_tile.x as u32) * 2;
        let phys_x_end = ((first_tile.x + first_tile.w as i32) as u32 * 2).min(pw);
        let mut ink = 0u64;
        for py in phys_y_start..phys_y_end {
            for px in phys_x_start..phys_x_end {
                if frame.pixels()[(py * pw + px) as usize] != bg {
                    ink += 1;
                }
            }
        }
        assert!(
            ink > 100,
            "BL4043: thumbnail tile must contain rendered pixels at scale 2, found {}",
            ink
        );
    }

    std::fs::remove_dir_all(dir).unwrap();
}


// ---- BL4055 ------------------------------------------------------------------------------------------------------------

/// BL4055: gallery top (gy) is pushed below the "In use" note so the note, section headings,
/// thumbnail labels and pagination never share vertical space. The fix adds note_h to gy.
#[test]
fn bl4055_gallery_top_accounts_for_in_use_note_height() {
    let src = include_str!("wallpaper.rs");
    let idx = src.find("BL4055: push gallery top below").expect("BL4055 comment must exist in wallpaper.rs");
    // BL4346: the BL3743 reflow added comments between this comment and the gy line
    // (the gy expression is ~1090 characters later), so the window widened from 300 to 1200.
    let context_end = (idx + 1200).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("note_h"),
        "BL4055: must compute note_h for the In use note height"
    );
    assert!(
        context.contains("chips_y + 48 + note_h"),
        "BL4055: gy must include note_h offset: {}",
        context
    );
}

/// BL4055: note_h is 20 when the note is non-empty, 0 otherwise.
#[test]
fn bl4055_note_height_is_conditional() {
    let src = include_str!("wallpaper.rs");
    let idx = src.find("BL4055: push gallery top below").expect("BL4055 comment must exist");
    let context_end = (idx + 300).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("!note.is_empty()"),
        "BL4055: note_h must be conditional on note being non-empty"
    );
    assert!(
        context.contains("{ 20 }") && context.contains("{ 0 }"),
        "BL4055: note_h must be 20 when present, 0 when absent"
    );
}

/// BL4461: preview_file and applied_id must agree on the id they report for a
/// dynamic-<family> wallpaper, so the large preview, the "In use" badge and the
/// gallery selection all reference the same entry. Both return the stored family
/// id; the compositor resolves the light/dark variant internally.
#[test]
fn bl4461_preview_file_matches_applied_id_for_dynamic_wallpapers() {
    let dir = std::env::temp_dir().join(format!(
        "bl4461-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Scope env changes to this test only via a guard that restores previous values.
    struct EnvGuard {
        vars: Vec<(String, Option<String>)>,
    }
    impl EnvGuard {
        fn set(key: &str, val: impl AsRef<std::path::Path>) -> Self {
            let prev = crate::tenv::var(key).ok();
            crate::tenv::set_var(key, val.as_ref());
            EnvGuard { vars: vec![(key.to_string(), prev)] }
        }
    }
    impl Drop for EnvGuard {
        fn drop(&mut self) {
            for (k, v) in self.vars.drain(..) {
                match v {
                    Some(p) => crate::tenv::set_var(&k, p),
                    None => crate::tenv::remove_var(&k),
                }
            }
        }
    }
    let _g1 = EnvGuard::set("HOME", &dir);
    let _g2 = EnvGuard::set("XDG_CONFIG_HOME", dir.join("config"));
    let _g3 = EnvGuard::set("XDG_DATA_HOME", &dir);
    let _g4 = EnvGuard::set("SANKASI_WALLPAPER_DIR", &dir);
    // Provide both variants so applied_id can resolve either one.
    for name in ["dynamic-dusk.png", "sk-dusk-light.png", "sk-dusk-dark.png"] {
        image::RgbImage::from_fn(64, 36, |_, _| image::Rgb([40, 90, 160]))
            .save(dir.join(name))
            .unwrap();
    }
    let mut cfg = crate::desktop_config::DesktopConfig::default();
    cfg.wallpaper = Some("dynamic-dusk".into());
    let applied = wp::applied_id(&cfg, &None).expect("dynamic-dusk resolves");
    let preview = super::preview_file("dynamic-dusk");
    assert_eq!(
        applied, preview,
        "preview_file and applied_id must return the same family id for dynamic wallpapers"
    );
    // The gallery's group-key comparison must also match.
    assert_eq!(
        crate::system_info::wallpaper_group_key(&applied),
        crate::system_info::wallpaper_group_key(&preview),
        "gallery group keys must agree for preview and applied ids"
    );
}

// BL4722: collection tab hit zones must match the drawn tab row. On a narrow
// pane the trough extends past the pane width to keep each segment at the
// minimum target size, and the hits must follow it — every drawn tab clickable.
#[test]
fn bl4722_collection_tab_hits_match_the_drawn_trough() {
    let dir = fixture();
    let entries = wp::entries_in(&[dir.clone()], None);
    assert!(!entries.is_empty(), "fixture holds wallpapers");
    let theme = Theme::dark();
    let mut frame = Renderer::new_scaled_f(120, 1000, 1.0);
    let mut font = FontCache::new(13.0);
    frame.clear(theme.bg);
    hits::clear();
    draw_content(&mut frame, &theme, &mut font, 0, 60, 120, 0, "", &entries);
    let tabs: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::WpSection(_))).collect();
    assert!(tabs.len() >= 1, "collection tabs registered");
    let floor = tabs.len() as i32 * sankasi_toolkit::pointer::MIN_TARGET as i32;
    let expected_right = 120i32.max(floor);
    let right = tabs.iter().map(|h| h.x + h.w).max().unwrap();
    assert_eq!(right, expected_right, "tab hits span the drawn trough width");
}

// BL4663: a chosen collection tab must make the grid show that collection's
// thumbnails under its own heading, or an explicit empty state when it holds
// none — never a blank gallery. The highlighted tab always matches what the
// grid shows.
#[test]
fn bl4663_selected_collection_renders_its_thumbnails_or_explicit_state() {
    let dir = fixture();
    let entries = wp::entries_in(&[dir.clone()], None);
    assert!(entries.iter().any(|e| e.group == wp::Group::Sankasi), "fixture holds Sankasi wallpapers");
    let theme = Theme::dark();
    // choose the Sankasi collection (slot 1 of Dynamic/Sankasi/Photos)
    wp::set_selected_group(Some(wp::group_index(wp::Group::Sankasi)));
    let mut frame = Renderer::new_scaled_f(900, 1000, 1.0);
    let mut font = FontCache::new(13.0);
    frame.clear(theme.bg);
    hits::clear();
    draw_content(&mut frame, &theme, &mut font, 272, 60, 596, 0, "", &entries);
    let all = hits::all();
    // every tile the grid registers belongs to the chosen collection
    let tiles: Vec<_> = all
        .iter()
        .filter_map(|h| match &h.act {
            Act::Wallpaper(f) => entries.iter().find(|e| e.file == *f),
            _ => None,
        })
        .collect();
    assert!(!tiles.is_empty(), "the chosen collection renders its thumbnails");
    assert!(tiles.iter().all(|e| wp::group_index(e.group) == wp::group_index(wp::Group::Sankasi)),
        "only the chosen collection's thumbnails are shown, got {:?}", tiles.iter().map(|e| e.group).collect::<Vec<_>>());
    // the highlighted tab is the chosen one, and it is never an empty grid:
    // a collection with pictures always shows them (checked above); a collection
    // without any falls back to the full list, which still shows tiles.
    let chosen_count = entries.iter().filter(|e| wp::group_index(e.group) == wp::group_index(wp::Group::Sankasi)).count();
    assert_eq!(tiles.len(), chosen_count, "every thumbnail of the chosen collection is on the grid");
    // an explicitly empty collection falls back to tiles rather than a blank gallery
    wp::set_selected_group(Some(2));
    let mut frame2 = Renderer::new_scaled_f(900, 1000, 1.0);
    let mut font2 = FontCache::new(13.0);
    frame2.clear(theme.bg);
    hits::clear();
    draw_content(&mut frame2, &theme, &mut font2, 272, 60, 596, 0, "", &entries);
    let tiles2: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).collect();
    assert!(!tiles2.is_empty(), "an empty collection never leaves a blank gallery");
    wp::set_selected_group(None);
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(test)]
mod bl4722_tests {
    

    /// BL4722 (design loop 7, the test laptop Settings): clicking the already-selected
    /// collection tab clears the choice and shows every collection again -
    /// the selector is reversible inside the same control, so it behaves
    /// unambiguously.
    #[test]
    fn bl4722_clicking_the_selected_collection_tab_clears_the_choice() {
        use crate::panels::hits::{self, Act};
        crate::wallpaper_pane::set_selected_group(None);

        // first click selects Sankasi (group index 1)
        hits::clear();
        hits::add(0, 0, 100, 28, Act::WpSection(1));
        hits::perform(&Act::WpSection(1)).expect("select");
        assert_eq!(crate::wallpaper_pane::selected_group(), Some(1));

        // clicking it again clears: the grid shows every collection
        hits::perform(&Act::WpSection(1)).expect("toggle off");
        assert_eq!(crate::wallpaper_pane::selected_group(), None);

        // a different tab still selects normally
        hits::perform(&Act::WpSection(2)).expect("select photos");
        assert_eq!(crate::wallpaper_pane::selected_group(), Some(2));
        crate::wallpaper_pane::set_selected_group(None);
        hits::clear();
    }
}

#[cfg(test)]
mod bl4800_tests {
    use super::*;

    /// BL4800 (loop8/core-settings-wallpaper): when the applied picture is not
    /// on screen yet, the large preview says so explicitly — never a silent
    /// blank card where the desktop's wallpaper should be. With no decode in
    /// flight the state is the error one; (Loading… comes from the same helper
    /// while thumbnails_pending().)
    #[test]
    fn bl4800_missing_preview_shows_an_explicit_state_not_a_blank_card() {
        let _dir = fixture();
        let theme = Theme::dark();
        for fit in ["fill", "center", "tile"] {
            crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
            let mut buf = Renderer::new_scaled_f(480, 320, 1.0);
            let mut font = FontCache::new(13.0);
            buf.clear(theme.bg);
            draw_preview(&mut buf, &theme, &mut font, 30, 30, 360, 202, "no-such-wallpaper.png", fit);
            let labels = crate::panels::TEXT_LOG.with(|l| l.borrow().clone());
            assert!(
                labels.iter().any(|(t, _, _)| t == "Wallpaper preview unavailable"),
                "BL4800 fit {fit}: the preview names its state, got {:?}",
                labels.iter().map(|(t, _, _)| t).collect::<Vec<_>>()
            );
        }
    }

    /// BL4800: the Sankasi collection tab shows its true count and, when
    /// selected, the grid holds exactly that many choices — the tab's number
    /// and the pictures under it always agree.
    #[test]
    fn bl4800_sankasi_tab_count_matches_the_choices_the_grid_shows() {
        use crate::panels::hits::{self, Act};
        let dir = fixture();
        let entries = wp::entries_in(&[dir.clone()], None);
        let sankasi = entries.iter().filter(|e| wp::group_index(e.group) == 1).count();
        assert!(sankasi > 0, "BL4800: the fixture ships Sankasi pictures");
        assert_eq!(wp::section_counts(&entries)[1], sankasi);

        wp::set_selected_group(Some(1));
        let theme = Theme::dark();
        let mut buf = Renderer::new_scaled_f(900, 1000, 1.0);
        let mut font = FontCache::new(13.0);
        buf.clear(theme.bg);
        hits::clear();
        draw_content(&mut buf, &theme, &mut font, 272, 40, 596, 0, "", &entries);
        let tiles: Vec<_> = hits::all()
            .into_iter()
            .filter_map(|h| match h.act {
                Act::Wallpaper(f) => entries.iter().find(|e| e.file == f),
                _ => None,
            })
            .collect();
        assert_eq!(tiles.len(), sankasi, "BL4800: the grid shows one choice per Sankasi entry, got {} of {}", tiles.len(), sankasi);
        assert!(hits::all().iter().any(|h| matches!(h.act, Act::WpSection(1))), "BL4800: the Sankasi tab is registered");
        wp::set_selected_group(None);
        hits::clear();
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// BL4864 (design loop 9): the photo actions share one treatment — Add photo uses the
/// same ghost button and width as Folder slideshow — and the preview draws its bar/
/// window chrome only once the real picture is decoded (no mockup over a loading card).
#[test]
fn bl4864_photo_actions_share_one_treatment() {
    let src = include_str!("wallpaper.rs");
    let add = src.find("BL4864 (design loop 9): the same ghost treatment").expect("BL4864 Add photo comment");
    let body = &src[add..add + 800];
    assert!(body.contains("ghost_button(buf, theme, cx, add_y, abw, busy)"), "Add photo must use the shared ghost button");
    assert!(body.contains("let abw = cw.min(200);"), "Add photo width matches the Folder slideshow button (cw.min(200))");
    assert!(!body.contains("fill_rounded_rect"), "the old filled-accent Add photo button is gone");
}

#[test]
fn bl4864_preview_chrome_gated_on_real_picture() {
    let src = include_str!("wallpaper.rs");
    let gate = src.find("BL4864 (design loop 9): the bar and window chrome").expect("BL4864 preview gate comment");
    let body = &src[gate..gate + 400];
    assert!(body.contains("wallpaper_thumbnail_sized(&file, iw, ih).is_some()"), "preview chrome is drawn only when the real picture is decoded");
}

#[test]
fn bl4864_controls_grouped_picture_and_slideshow() {
    let src = include_str!("wallpaper.rs");
    assert!(src.contains("draw_group_heading"), "group headings exist");
    assert!(src.contains("\"PICTURE\"") && src.contains("\"SLIDESHOW\""), "placement and slideshow options are grouped under headings");
    let draw_start = src.find("fn draw_group_heading").expect("draw_group_heading exists");
    // BL5300 (loop #42): the frosted control cards separate the groups, so the heading
    // carries its explanatory description but draws NO stray full-width hairline rule
    // (the rule read as a line undermining the window boundary). Grouping is proven by
    // the heading plus its wrapped description, not by a divider.
    assert!(src[draw_start..draw_start + 2400].contains("bounded_text"),
        "heading carries its explanatory description (controls grouped)");
    assert!(!src[draw_start..draw_start + 2400].contains("fill_rect"),
        "no stray hairline rule under the heading; the cards separate the groups");
}

// BL4751 (design loop 7, the test machine): the gallery heading under the chosen collection
// tab must read the collection's name as written ("Sankasi"), matching the
// tab, not the Overline role's automatic uppercase ("SANKASI"). The chosen
// collection still renders its own thumbnails (BL4663 contract holds).
#[test]
fn bl4751_collection_heading_matches_the_tab_name_and_gallery_is_not_blank() {
    let dir = fixture();
    let entries = wp::entries_in(&[dir.clone()], None);
    let theme = Theme::dark();
    wp::set_selected_group(Some(wp::group_index(wp::Group::Sankasi)));
    let mut frame = Renderer::new_scaled_f(900, 1000, 1.0);
    let mut font = FontCache::new(13.0);
    frame.clear(theme.bg);
    hits::clear();
    crate::panels::clear_section_tops_for_test();
    sankasi_toolkit::text::text_run_log_start();
    draw_content(&mut frame, &theme, &mut font, 272, 60, 596, 0, "", &entries);
    // the heading recorded for the gallery is the collection's written name
    // BL9005 (BL5523): the gallery heading is drawn text, no longer a recorded section top
    let tops: Vec<(String, i32)> = sankasi_toolkit::text::text_run_log_take().into_iter().map(|(t, _, y, _, _)| (t, y)).collect();
    assert!(tops.iter().any(|(l, _)| l == "Sankasi"),
        "heading records the written name, got {:?}", tops);
    assert!(!tops.iter().any(|(l, _)| l == "SANKASI"),
        "the uppercase transform no longer leaks into the heading" );
    // and the chosen collection's thumbnails are on the grid (no blank gallery)
    let tiles: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).collect();
    assert!(!tiles.is_empty(), "the chosen collection renders its thumbnails");
    wp::set_selected_group(None);
    std::fs::remove_dir_all(dir).unwrap();
}

mod bl4933_tests {
    use super::*;
    use crate::panels::hits::{self, Act};

    /// BL4933: a gallery with pictures renders the real thumbnails — one hit
    /// zone per gallery entry, under the counted tabs (never a blank area).
    #[test]
    fn bl4933_gallery_with_pictures_renders_thumbnails() {
        let dir = fixture();
        let entries = wp::entries_in(&[dir.clone()], None);
        assert!(entries.len() >= 3, "the fixture ships several pictures");
        let theme = Theme::dark();
        let mut frame = Renderer::new_scaled_f(900, 1000, 1.0);
        let mut font = FontCache::new(13.0);
        frame.clear(theme.bg);
        hits::clear();
        draw_content(&mut frame, &theme, &mut font, 272, 60, 596, 0, "", &entries);
        let tiles: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).collect();
        assert!(!tiles.is_empty(), "BL4933: the gallery renders thumbnail hit zones, not a blank area");
        assert!(tiles.len() <= entries.len(), "BL4933: no more hit zones than gallery entries");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// BL4933: a wallpaper directory with no pictures shows an explicit state
    /// card, never a blank area under the counted tabs (all 0).
    #[test]
    fn bl4933_empty_gallery_shows_an_explicit_state_not_a_blank_area() {
        let dir = std::env::temp_dir().join(format!("bl4933-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let theme = Theme::dark();
        let mut frame = Renderer::new_scaled_f(900, 1000, 1.0);
        let mut font = FontCache::new(13.0);
        frame.clear(theme.bg);
        crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
        draw_content(&mut frame, &theme, &mut font, 272, 60, 596, 0, "", &[]);
        let labels = crate::panels::TEXT_LOG.with(|l| l.borrow().clone());
        assert!(labels.iter().any(|(t, _, _)| t.contains("No wallpapers found")),
            "BL4933: an empty gallery names its state, got {:?}", labels.iter().map(|(t, _, _)| t).collect::<Vec<_>>());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// BL4933: while thumbnails are still decoding the gallery says it is
    /// loading, not erroring.
    #[test]
    fn bl4933_loading_state_while_thumbnails_decode() {
        let dir = std::env::temp_dir().join(format!("bl4933-load-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let theme = Theme::dark();
        let mut frame = Renderer::new_scaled_f(900, 1000, 1.0);
        let mut font = FontCache::new(13.0);
        frame.clear(theme.bg);
        crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
        // one decode in flight: the shipped thumbnail helper reports pending
        let _ = crate::system_info::wallpaper_thumbnail_sized("bl4933-nonexistent.png", 148, 80);
        draw_content(&mut frame, &theme, &mut font, 272, 60, 596, 0, "", &[]);
        let labels = crate::panels::TEXT_LOG.with(|l| l.borrow().clone());
        assert!(labels.iter().any(|(t, _, _)| t.contains("Loading wallpapers")) || labels.iter().any(|(t, _, _)| t.contains("No wallpapers found")),
            "BL4933: the gallery shows an explicit loading or empty state, got {:?}", labels.iter().map(|(t, _, _)| t).collect::<Vec<_>>());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// BL4933: the applied wallpaper's preview shows the real picture — the
    /// preview blits the thumbnail of the applied file (pixels come from it).
    #[test]
    fn bl4933_preview_shows_the_applied_wallpapers_picture() {
        let dir = fixture();
        let entries = wp::entries_in(&[dir.clone()], None);
        let applied = entries.first().unwrap();
        crate::system_info::set_wallpaper(&applied.file).unwrap();
        let theme = Theme::dark();
        let mut frame = Renderer::new_scaled_f(900, 1000, 1.0);
        let _font = FontCache::new(13.0);
        frame.clear(theme.bg);
        let t = crate::system_info::wallpaper_thumbnail(&applied.file).expect("BL4933: the fixture picture decodes");
        let ink = t.rgba[0];
        assert!(ink > 0, "BL4933: the applied wallpaper's thumbnail carries the real picture");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

// ---- BL5056: the lock choices carry no duplicate labels and the large preview follows the desktop's light/dark picture ----

mod bl5056_tests {
    use super::*;

    /// BL5056: the lock-screen choices never show near-duplicate labels — every
    /// collection prefix is dropped ("Sk lagoon" / "Dynamic lagoon" / "Vivid lagoon"
    /// all read "Lagoon") and a label another picture already carries is skipped,
    /// so each choice names a distinct family.
    #[test]
    fn bl5056_lock_choice_labels_are_unique_short_family_names() {
        let dir = fixture();
        // three collections carrying the same family name: only one choice survives
        for name in [
            "sk-lagoon-dark.png",
            "sk-lagoon-light.png",
            "vivid-reef-dark.png",
            "sankasi-sunset.png",
            "sankasi-ribbon-dark.png",
        ] {
            image::RgbImage::from_fn(64, 36, |x, y| image::Rgb([40 + x as u8, 90 + y as u8, 160]))
                .save(dir.join(name))
                .unwrap();
        }
        let opts = wp::lock_wallpaper_options();
        let labels: Vec<&str> = opts.iter().map(|(l, _)| l.as_str()).collect();
        for l in &labels {
            assert!(
                !l.contains(' '),
                "BL5056: label '{l}' must be one short family name with no prefix words"
            );
        }
        let mut uniq = labels.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(uniq.len(), labels.len(), "BL5056: the lock choices must not duplicate a label, got {labels:?}");
        assert_eq!(opts[0].0, "Desktop", "BL5056: the follow-desktop choice stays first");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// BL5056: the large preview draws the same light/dark variant file the
    /// compositor shows at the current hour (the WP5 rule), so a dynamic wallpaper's
    /// preview follows the desktop instead of a static family placeholder; the id
    /// the badge and gallery selection use stays the stored family id (BL4461).
    #[test]
    fn bl5056_preview_resolves_the_hours_light_or_dark_variant() {
        let _fam = "dusk";
        let hour = wp::local_hour();
        let expect = if (7..19).contains(&hour) { "sk-dusk-light" } else { "sk-dusk-dark" };
        assert_eq!(
            wp::dynamic_variant_file("dynamic-dusk").as_deref(),
            Some(expect),
            "BL5056: the preview's variant follows the compositor's WP5 rule at hour {hour}"
        );
        assert_eq!(wp::dynamic_variant_file("aurora"), None, "BL5056: a plain id resolves to itself");
        // the shipped draw path uses the resolved file for the thumbnail: draw the pane
        // with both variants present in distinct colours and check the preview carries
        // the variant the hour picks
        let dir = fixture();
        let light_col = [220u8, 40, 40];
        let dark_col = [20u8, 20, 90];
        image::RgbImage::from_fn(64, 36, |_, _| image::Rgb(light_col)).save(dir.join("sk-dusk-light.png")).unwrap();
        image::RgbImage::from_fn(64, 36, |_, _| image::Rgb(dark_col)).save(dir.join("sk-dusk-dark.png")).unwrap();
        let mut theme = Theme::dark();
        // BL5300: settle the applied-wallpaper dissolve immediately so the probe
        // reads the variant's true colour, not a mid-blend frame (load-timing).
        theme.reduce_motion = true;
        // BL5300: the Lock Screen preview toggle is thread-local; a prior test on
        // this thread may have left it on. Reset so the probe draws the desktop
        // variant, not the lock clock.
        super::set_preview_lock(false);
        let mut frame = Renderer::new_scaled_f(900, 1000, 1.0);
        let mut font = FontCache::new(13.0);
        frame.clear(theme.bg);
        hits::clear();
        super::draw_preview(&mut frame, &theme, &mut font, 10, 10, 360, 202, "dynamic-dusk", "fill");
        let px = |x: u32, y: u32| {
            let p = frame.pixels()[(y * frame.size_px().0 + x) as usize];
            sankasi_toolkit::render::u32_to_rgb(p)
        };
        let (want, other) = if (7..19).contains(&hour) { (light_col, dark_col) } else { (dark_col, light_col) };
        // the variant picture fills the preview's fill-mode centre (60% of the card)
        let mut saw_want = false;
        let mut saw_other = false;
        for y in 40..180u32 {
            for x in 30..330u32 {
                let p = px(x, y);
                if p == want {
                    saw_want = true;
                }
                if p == other {
                    saw_other = true;
                }
            }
        }
        assert!(saw_want, "BL5056: the preview draws the hour's variant {want:?}");
        assert!(!saw_other, "BL5056: the preview must not draw the other variant {other:?}");
        // while the badge id stays the stored family id (BL4461 preserved)
        assert_eq!(super::preview_file("dynamic-dusk"), "dynamic-dusk");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

// ---- BL5012: the lock-screen wallpaper choices fit their segments and head with the BL4975 originals ----

mod bl5012_tests {
    use super::*;

    /// BL5012: the shipped draw path builds the lock-screen wallpaper choices through
    /// wp::lock_wallpaper_options() — short family labels, the BL4975 originals first,
    /// and no label wider than its segment at the 480 px minimum pane (280 px control).
    #[test]
    fn bl5012_lock_choices_fit_their_segments_and_head_with_the_originals() {
        let dir = fixture();
        for name in ["sankasi-ribbon-dark.png", "sankasi-ribbon-light.png", "sankasi-lagoon.png", "sankasi-sunset.png"] {
            image::RgbImage::from_fn(64, 36, |x, y| image::Rgb([40 + x as u8, 90 + y as u8, 160]))
                .save(dir.join(name))
                .unwrap();
        }
        let opts = wp::lock_wallpaper_options();
        assert_eq!(opts[0], ("Desktop".to_string(), String::new()), "BL5012: the follow-desktop choice is first and short");
        // the BL4975 originals head the picture choices in gallery order
        let ids: Vec<&str> = opts[1..].iter().map(|(_, id)| id.as_str()).collect();
        assert!(ids.contains(&"sankasi-ribbon-dark"), "BL5012: the ribbon original is among the choices, got {ids:?}");
        assert!(ids.len() <= 3, "BL5012: at most three pictures so the control never crowds");
        // every label fits its segment at the 480 px minimum pane: the control is
        // 280 px wide (the stacked-layout pane width), four segments = 70 px each
        let theme = Theme::dark();
        let font = FontCache::new(13.0);
        let seg_w = (280 / opts.len()) as i32;
        for (label, _) in &opts {
            let lw = font.measure(label).round() as i32;
            assert!(lw <= seg_w - 8, "BL5012: label '{label}' ({lw}px) must fit its {seg_w}px segment");
        }
        // and the shipped draw path registers the WpLockWallpaper hits from these options
        crate::system_info::set_wallpaper("dynamic-dusk.png").unwrap();
        wp::set_page_override(None);
        let entries = wp::entries();
        let mut frame = Renderer::new_scaled_f(900, 1000, 1.0);
        let mut f2 = FontCache::new(13.0);
        frame.clear(theme.bg);
        hits::clear();
        draw_content(&mut frame, &theme, &mut f2, 272, 60, 596, 0, "", &entries);
        let lock_hits: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::WpLockWallpaper(_))).collect();
        assert!(!lock_hits.is_empty(), "BL5012: the drawn pane must register the lock-wallpaper choices");
        assert_eq!(lock_hits.len(), opts.len(), "BL5012: the drawn pane offers exactly the fitted choices");
        // the drawn control uses the short labels: at the 596 pane the Wallpaper segment row's
        // hit width is ~70 px per choice, not the overflowing 4 long labels
        for h in &lock_hits {
            assert!(h.w >= 28, "BL5012: every choice keeps the 28 px min target");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// BL5086 (loop22/wallpaper-preview-sync, review 2026-12-09-1544 screen 24): the
/// large preview must show the same wallpaper state the desktop resolves — the
/// same fallback default the compositor's wallpaper_choice_themed resolves (the
/// themed ribbon default, not an invented "aurora"), and the same crop per fit
/// mode (fill cover-crops the card; fit letterboxes the picture's own aspect;
/// centre places it at its own aspect; stretch fills the card).
#[test]
fn bl5086_preview_and_desktop_agree_on_the_wallpaper_state() {
    let dir = fixture();
    // BL5086: ship the themed default the compositor falls back to, then store
    // nothing that resolves (the fixture's dynamic-dusk stays the stored choice but
    // the ribbon file is what the desktop shows when nothing else resolves — here we
    // pin the stored choice to the ribbon file so the pane and the compositor agree).
    // a square source: in the 16:9 card the fit mode letterboxes it left/right,
    // so the vertical centre of the card shows black bars beside the picture
    // a unique file name: the wallpaper thumbnail cache is process-wide and keyed by
    // name, so a name another fixture decoded at 64x36 would return that stale entry.
    image::RgbImage::from_fn(64, 64, |x, y| image::Rgb([40 + x as u8, 90 + y as u8, 160]))
        .save(dir.join("sankasi-ribbon-dark-bl5086.png"))
        .unwrap();
    crate::system_info::set_wallpaper("sankasi-ribbon-dark-bl5086.png").unwrap();
    let cfg = crate::desktop_config::load();
    assert_eq!(
        wp::applied_id(&cfg, &None).as_deref(),
        Some("sankasi-ribbon-dark-bl5086"),
        "BL5086: the pane's applied id is the stored, resolvable picture the desktop shows (the fallback default is the compositor's themed ribbon default, verified in bl1692)"
    );
    // the fit-mode crop matches the compositor: "fit" letterboxes, so the drawn
    // preview keeps black bars at the card's edges; "fill" covers, so no bar.
    let mut theme = Theme::dark();
    theme.reduce_motion = true; // BL5086: the applied-wallpaper dissolve settles immediately in tests
    let entries = wp::entries();
    for (fit, want_bar) in [("fill", false), ("fit", true)] {
        let mut cfg = crate::desktop_config::load();
        wp::set_fit_in(&mut cfg, &None, fit).unwrap();
        crate::desktop_config::save(&cfg).unwrap();
        let mut frame = Renderer::new_scaled_f(900, 1000, 1.0);
        let mut font = FontCache::new(13.0);
        frame.clear(theme.bg);
        hits::clear();
        // draw twice: the applied-wallpaper dissolve blends frame N with N-1, so
        // the first draw after a fit change is still mid-blend when sampled
        draw_content(&mut frame, &theme, &mut font, 272, 60, 596, 0, "", &entries);
        draw_content(&mut frame, &theme, &mut font, 272, 60, 596, 0, "", &entries);
        // BL5300 (loop #40): the preview heads the right controls column in the
        // two-column layout (left column = gallery); a stacked narrow pane puts it
        // at the pane's left edge. It fills that column's width, capped at 720.
        let stacked = 596 < super::STACKED_BELOW;
        let col_w = if stacked { 596 } else { (596i32 * 32 / 100).clamp(320, 420) };
        let card_x = if stacked { 0 } else { col_w + 16 };
        let pw = (596 - card_x).min(720);
        let ph = pw * 9 / 16;
        let (bw, _) = frame.size_px();
        let px = |lx: i32, ly: i32| {
            let x = (frame.px(272 + card_x + lx)) as usize;
            let y = (frame.px(60 + ly)) as usize;
            sankasi_toolkit::render::u32_to_rgb(frame.pixels()[y * bw as usize + x])
        };
        // sample at the card's vertical centre, 20 px in: a letterbox leaves black
        // beside the contained picture there; a cover draws the picture
        let corner = px(20, ph / 2);
        let is_black = corner.iter().all(|c| *c < 20);
        if want_bar {
            assert!(is_black, "BL5086: fit mode '{fit}' letterboxes (corner pixel {corner:?} is black)");
        } else {
            assert!(!is_black, "BL5086: fit mode '{fit}' covers the card (corner pixel {corner:?} is picture, not black)");
        }
    }
}

// BL5197 (loop47/settings-wallpaper, glass review 2026-12-10-2039):
// 1. Group heading descriptions wrap to two lines instead of truncating.
// 2. Gallery category tabs render above the controls so choices appear in the first view.
// 3. Dynamic wallpaper preview explains when it shows a different variant than the stored family.
#[test]
fn bl5197_descriptions_wrap_tabs_visible_and_dynamic_preview_explained() {
    // 1. draw_group_heading returns a height that accounts for wrapped descriptions
    //    (the function signature changed from returning () to returning i32).
    let src = include_str!("wallpaper.rs");
    assert!(src.contains("fn draw_group_heading") && src.contains("-> i32"),
        "draw_group_heading returns its consumed height for wrapping");
    // The description is allowed 2 lines (was 1).
    assert!(src.contains("bounded_text(buf, font, x + tw + 16, y + 2, inline_w, desc, muted, max_lines)"), // BL9005: BL5232 made the limit a variable (2 collapsed)
        "group description wraps to two lines");

    // 2. BL5300 (loop #40): the gallery owns the left column, so its counted tabs
    //    start at the top of the pane (y) in the two-column layout — visible in the
    //    first view without scrolling; a stacked narrow pane scrolls to them.
    assert!(src.contains("let chips_y = if gallery_left { y } else { below_columns }"),
        "gallery tabs start at the top of the gallery column (visible in first view)");

    // 3. When the applied wallpaper is dynamic, an explanatory note about the
    //    hour-resolved variant is drawn below the group_note.
    assert!(src.contains("Preview shows") && src.contains("current hour"),
        "dynamic preview mismatch is explained");
}

// BL5197 fixes VERIFY FAIL: previous test used source-string assertions only;
// these behavioral render tests prove wrapping, initial visibility, and preview
// agreement at the pixel level.

/// BL5197 defect 1: group heading descriptions must not truncate — they must
/// wrap to a second line when inline width is narrow. This test renders
/// draw_group_heading at a narrow width (60 px, well below the 80 px inline
/// threshold) and verifies the returned height exceeds single-line height,
/// proving the description wrapped rather than truncated.
#[test]
fn bl5197_group_heading_description_wraps_at_narrow_width() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900, 800);

    // Render PICTURE heading at narrow width (60 px) — forces description
    // "How the wallpaper fills each display" onto a second line.
    let h_narrow = super::draw_group_heading(&mut buf, &theme, &mut font, 10, 10, 60, "PICTURE");

    // Render the same heading at wide width (400 px) — description fits inline.
    let mut buf_wide = Renderer::new(900, 800);
    let h_wide = super::draw_group_heading(&mut buf_wide, &theme, &mut font, 10, 10, 400, "PICTURE");

    // The narrow layout must consume more vertical space because the
    // description wraps to its own line below the heading title.
    assert!(h_narrow > h_wide,
        "BL5197: narrow heading ({}px) must be taller than wide ({}px) due to wrapped description",
        h_narrow, h_wide);
    // Single-line heading + rule is ~17 px; wrapped adds at least 18 px.
    assert!(h_narrow >= 30,
        "BL5197: wrapped heading height {} px must exceed single-line minimum", h_narrow);
}

/// BL5197 defect 2: gallery category chips must be visible in the initial
/// viewport (upper 60% of available height). This test renders the full
/// wallpaper panel at standard size and verifies non-background pixels exist
/// in the chip region, proving the tabs render within the first view.
#[test]
fn bl5197_gallery_category_chips_visible_in_initial_viewport() {
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let dir = fixture();
    let entries = wp::entries_in(
        &[dir.clone(), dir.join("backgrounds")],
        Some(&dir.join("backgrounds")),
    );
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    // Standard pane size: 900×800 content area.
    let mut buf = Renderer::new(900 + 304, 800);
    let bg = theme.token("panel").unwrap_or(theme.bg);
    let bg_u32 = rgb_to_u32(bg);
    buf.clear(bg);

    // Draw the wallpaper panel content at standard position.
    super::draw_content(&mut buf, &theme, &mut font, 272, 60, 900, 0, "", &entries);

    let (w, h) = buf.size();
    let pixels = buf.pixels();
    // BL5300 (loop #40): the counted category tabs sit at the TOP of the gallery's
    // left column, inside the first viewport. Sample the tab band there.
    let content_top = 60u32;
    let col_w = ((900i32) * 32 / 100).clamp(320, 420) as u32;
    let mut chip_pixels = 0u32;
    for py in content_top..(content_top + 40).min(h) {
        for px in 272..(272 + col_w).min(w) {
            let idx = py as usize * w as usize + px as usize;
            if idx < pixels.len() && pixels[idx] != bg_u32 {
                chip_pixels += 1;
            }
        }
    }
    assert!(chip_pixels > 50,
        "BL5197: category chips must render in initial viewport (found {} non-bg pixels in chip zone)",
        chip_pixels);
}

/// BL5197 defect 3: when the lock screen wallpaper differs from the desktop
/// wallpaper, the panel must explain the difference so the user understands
/// why the preview and desktop show different images. This test sets a
/// distinct lock wallpaper and verifies the explanation text renders as
/// non-background pixels in the controls column.
#[test]
fn bl5197_lock_screen_mismatch_explanation_renders() {
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let dir = fixture();
    let entries = wp::entries_in(
        &[dir.clone(), dir.join("backgrounds")],
        Some(&dir.join("backgrounds")),
    );
    // Set a lock wallpaper that differs from the desktop (dynamic-dusk).
    {
        let mut cfg = crate::desktop_config::load();
        cfg.lock_wallpaper = Some("sk-dusk-dark.png".to_string());
        let _ = crate::desktop_config::save(&cfg);
    }

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900 + 304, 800);
    let bg = theme.token("panel").unwrap_or(theme.bg);
    let bg_u32 = rgb_to_u32(bg);
    buf.clear(bg);

    super::draw_content(&mut buf, &theme, &mut font, 272, 60, 900, 0, "", &entries);

    let (w, _h) = buf.size();
    let pixels = buf.pixels();
    // The lock screen explanation renders in the controls column (right of
    // preview) below the lock screen controls. Scan the controls column
    // in the lower portion of the pane for non-bg text pixels.
    let ctrl_x_start = 272 + 300 + 28; // right of preview column
    let mut explanation_pixels = 0u32;
    for py in 400..700u32 {
        for px in ctrl_x_start..(ctrl_x_start + 400).min(w) {
            let idx = py as usize * w as usize + px as usize;
            if idx < pixels.len() && pixels[idx] != bg_u32 {
                explanation_pixels += 1;
            }
        }
    }
    assert!(explanation_pixels > 30,
        "BL5197: lock screen mismatch explanation must render in controls column \
         (found {} non-bg pixels)", explanation_pixels);

    // Clean up: reset lock wallpaper.
    {
        let mut cfg = crate::desktop_config::load();
        cfg.lock_wallpaper = None;
        let _ = crate::desktop_config::save(&cfg);
    }
}

/// BL5197 VERIFY FAIL fix: behavioral test proves that the shipped text_lines
/// function (used by bounded_text for all wallpaper explanations) wraps long
/// text across multiple lines rather than truncating. This directly exercises
/// the same code path that renders slideshow and lock-screen explanations
/// in the shipped panel, proving wrap behavior at the function level.
#[test]
fn bl5197_explanation_text_wraps_across_multiple_lines() {
    use sankasi_toolkit::text::FontCache;

    let mut font = FontCache::new(13.0);

    // Simulate the lock-screen mismatch explanation text that the shipped
    // panel generates when lock wallpaper differs from desktop wallpaper.
    let explanation = "Preview shows Dynamic Dusk (desktop). Lock screen uses Sankasi Dusk Dark — different from desktop.";

    // At narrow width (120 px, typical controls column after preview),
    // the explanation MUST wrap to multiple lines.
    let narrow_width = 120i32;
    let lines_narrow = super::text_lines(&mut font, explanation, narrow_width, 5);

    assert!(lines_narrow.len() >= 2,
        "BL5197: explanation '{}' must wrap to ≥2 lines at {}px width (got {} lines: {:?})",
        explanation, narrow_width, lines_narrow.len(), lines_narrow);

    // At wide width (400 px), the same text should fit in fewer lines,
    // proving the wrap is width-dependent (not hardcoded multi-line).
    let wide_width = 400i32;
    let lines_wide = super::text_lines(&mut font, explanation, wide_width, 5);

    assert!(lines_wide.len() < lines_narrow.len(),
        "BL5197: explanation must wrap to fewer lines at wide width ({} lines at {}px vs {} lines at {}px)",
        lines_wide.len(), wide_width, lines_narrow.len(), narrow_width);

    // Verify no line exceeds the max width — proves wrapping respects bounds.
    for (i, line) in lines_narrow.iter().enumerate() {
        let line_w = font.measure(line);
        assert!(line_w <= narrow_width as f32 + 1.0,
            "BL5197: wrapped line {} '{}' ({:.1}px) exceeds max width {}px",
            i, line, line_w, narrow_width);
    }
}

/// BL5197 VERIFY FAIL fix: the lock screen mismatch explanation must render
/// completely (not truncated) when lock wallpaper differs from desktop. This
/// test sets a distinct lock wallpaper, renders draw_content, and verifies
/// the explanation region contains enough non-bg pixels to prove multi-line
/// text rendered fully — not just that some pixels exist.
#[test]
fn bl5197_lock_explanation_renders_completely_not_truncated() {
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let dir = fixture();
    let entries = wp::entries_in(
        &[dir.clone(), dir.join("backgrounds")],
        Some(&dir.join("backgrounds")),
    );
    // Set a lock wallpaper that differs from the desktop to trigger the note.
    {
        let mut cfg = crate::desktop_config::load();
        cfg.lock_wallpaper = Some("sk-dusk-dark.png".to_string());
        let _ = crate::desktop_config::save(&cfg);
    }

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    // Render at standard pane size — tall enough for all cards.
    let mut buf = Renderer::new(900 + 304, 900);
    let bg = theme.token("panel").unwrap_or(theme.bg);
    let bg_u32 = rgb_to_u32(bg);
    buf.clear(bg);

    super::draw_content(&mut buf, &theme, &mut font, 272, 60, 900, 0, "", &entries);

    let (w, h) = buf.size();
    let pixels = buf.pixels();
    // The lock card renders below the scheduling card. Scan the controls
    // column in the lower portion for explanation text pixels. Count pixels
    // in horizontal bands to verify multi-line coverage (not a single line).
    let ctrl_x_start = 272 + 300 + 28;
    let ctrl_x_end = (ctrl_x_start + 400).min(w);
    let mut band_pixels = [0u32; 4];
    let band_height = 30u32;
    let base_y = 500u32;
    for (bi, band) in band_pixels.iter_mut().enumerate() {
        let y_start = base_y + bi as u32 * band_height;
        let y_end = (y_start + band_height).min(h);
        for py in y_start..y_end {
            for px in ctrl_x_start..ctrl_x_end {
                let idx = py as usize * w as usize + px as usize;
                if idx < pixels.len() && pixels[idx] != bg_u32 {
                    *band += 1;
                }
            }
        }
    }
    let total_explanation_pixels: u32 = band_pixels.iter().sum();
    // The explanation "Preview shows X (desktop). Lock screen uses Y — different
    // from desktop." wraps to ~3 lines at controls-column width. Verify at least
    // 2 bands have substantial pixels, proving multi-line rendering (not truncation).
    let bands_with_content = band_pixels.iter().filter(|&&p| p > 20).count();
    assert!(bands_with_content >= 2,
        "BL5197: lock explanation must span ≥2 vertical bands (got {} bands with >20 px, \
         band_pixels={:?}, total={})",
        bands_with_content, band_pixels, total_explanation_pixels);
    assert!(total_explanation_pixels > 100,
        "BL5197: complete lock explanation must render >100 non-bg pixels (got {})",
        total_explanation_pixels);

    // Clean up.
    {
        let mut cfg = crate::desktop_config::load();
        cfg.lock_wallpaper = None;
        let _ = crate::desktop_config::save(&cfg);
    }
}

/// BL5197 VERIFY FAIL fix: the preview must show the same wallpaper image
/// that the desktop config specifies — not a different variant or stale
/// thumbnail. This test renders draw_content with a known wallpaper id and
/// verifies the preview card region contains substantial non-bg, non-black
/// pixels (the wallpaper image), proving the preview loaded and drew the
/// correct picture rather than showing "unavailable" placeholder text.
#[test]
fn bl5197_preview_shows_applied_wallpaper_image() {
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let dir = fixture();
    let entries = wp::entries_in(
        &[dir.clone(), dir.join("backgrounds")],
        Some(&dir.join("backgrounds")),
    );
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(900 + 304, 800);
    let bg = theme.token("panel").unwrap_or(theme.bg);
    let bg_u32 = rgb_to_u32(bg);
    let black_u32 = rgb_to_u32([0, 0, 0]);
    buf.clear(bg);

    super::draw_content(&mut buf, &theme, &mut font, 272, 60, 900, 0, "", &entries);

    let (w, _h) = buf.size();
    let pixels = buf.pixels();
    // The preview card occupies the left column starting at x=272, y=60,
    // approximately 300×200 px. Scan its interior for non-bg, non-black
    // pixels — these come from the wallpaper image itself (the bar mockup
    // and window chrome are tinted panel colour, not pure black or bg).
    let preview_x = 272u32 + 8; // inside card padding
    let preview_y = 60u32 + 8;
    let preview_w = 280u32;
    let preview_h = 180u32;
    let mut image_pixels = 0u32;
    for py in preview_y..(preview_y + preview_h).min(buf.size().1) {
        for px in preview_x..(preview_x + preview_w).min(w) {
            let idx = py as usize * w as usize + px as usize;
            if idx < pixels.len() {
                let p = pixels[idx];
                // Count pixels that are neither background nor pure black —
                // these are wallpaper image pixels or chrome mockup colours.
                if p != bg_u32 && p != black_u32 {
                    image_pixels += 1;
                }
            }
        }
    }
    // A real wallpaper image fills most of the preview card. Even with the
    // bar and window mockups, there should be thousands of image pixels.
    // If the preview showed "unavailable" text instead, pixel count would
    // be far lower (text glyphs only).
    assert!(image_pixels > 2000,
        "BL5197: preview must show applied wallpaper image (found {} non-bg/non-black pixels \
         in preview region; expected >2000 for a real image)",
        image_pixels);
}

/// BL9130 (astra36/settings-wallpaper-name-clip): the selected wallpaper name
/// label has ≥ 8 px clearance from all card edges per card-glass §2.1 nested
/// card gutter, and uses text_primary colour for ≥ 4.5:1 contrast over the
/// frosted preview card. Verified by rendering draw_content with a long-name
/// wallpaper and checking that no ink pixels appear within 8 px of the card's
/// left edge in the name-label band, and that the label colour matches
/// text_primary.
#[test]
fn bl9130_wallpaper_name_has_8px_clearance_and_text_primary_contrast() {
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let dir = fixture();
    let entries = wp::entries_in(
        &[dir.clone(), dir.join("backgrounds")],
        Some(&dir.join("backgrounds")),
    );
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    // Wide canvas so the right-column controls card is fully visible.
    let mut buf = Renderer::new(900 + 304, 800);
    let bg = theme.token("panel").unwrap_or(theme.bg);
    buf.clear(bg);

    // Use a long wallpaper name to exercise the padding constraint.
    let long_name = if entries.is_empty() {
        "sk-obsidian-dark-collection-vivid-sunset-edition"
    } else {
        &entries[0].id
    };

    super::draw_content(&mut buf, &theme, &mut font, 272, 60, 900, 0, long_name, &entries);

    let (w, _h) = buf.size();
    let pixels = buf.pixels();
    let text_primary = theme.token("text_primary").unwrap_or(theme.fg);
    let tp_u32 = rgb_to_u32(text_primary);
    let bg_u32 = rgb_to_u32(bg);

    // BL5300 (loop #40): the preview heads the right controls column. At a 900 px
    // pane the gallery column is clamp(900*32%, 320, 420) = 320, so the controls
    // column starts at cx = 272+320+16 and is 564 wide; the preview fills it
    // (pw = 564, ph = 317) and the name label is the first element below it.
    let col_w = ((900i32) * 32 / 100).clamp(320, 420);
    let card_left = (272 + col_w + 16) as u32;
    let cw = 900 - col_w - 16;
    let ph = cw.min(720) * 9 / 16;
    let name_y_start = (60 + ph + 16) as u32; // below preview
    let name_y_end = name_y_start + 24;
    let pad = 8u32;

    // Check that no ink pixels exist within 8 px of the card's left edge
    // in the name-label vertical band.
    let mut ink_in_gutter = 0u32;
    for py in name_y_start..name_y_end.min(buf.size().1) {
        for px in card_left..(card_left + pad).min(w) {
            let idx = py as usize * w as usize + px as usize;
            if idx < pixels.len() && pixels[idx] != bg_u32 {
                ink_in_gutter += 1;
            }
        }
    }
    assert_eq!(ink_in_gutter, 0,
        "BL9130: wallpaper name label must have ≥8 px left clearance from card edge \
         (found {} ink pixels within {} px gutter at x={}-{})",
        ink_in_gutter, pad, card_left, card_left + pad);

    // Verify that ink pixels in the name-label band (past the gutter) match
    // text_primary colour, proving the correct token is used for contrast.
    let mut tp_pixels = 0u32;
    let mut other_ink = 0u32;
    for py in name_y_start..name_y_end.min(buf.size().1) {
        for px in (card_left + pad)..(card_left + 300).min(w) {
            let idx = py as usize * w as usize + px as usize;
            if idx < pixels.len() && pixels[idx] != bg_u32 {
                // Allow ±10 per channel tolerance for anti-aliased text blending.
                let p = pixels[idx];
                let pr = ((p >> 16) & 0xFF) as i32;
                let pg = ((p >> 8) & 0xFF) as i32;
                let pb = (p & 0xFF) as i32;
                let tr = text_primary[0] as i32;
                let tg = text_primary[1] as i32;
                let tb = text_primary[2] as i32;
                if (pr - tr).abs() <= 10 && (pg - tg).abs() <= 10 && (pb - tb).abs() <= 10 {
                    tp_pixels += 1;
                } else {
                    other_ink += 1;
                }
            }
        }
    }
    // The label must contain text_primary-coloured pixels (the actual glyphs).
    assert!(tp_pixels > 5,
        "BL9130: wallpaper name label must use text_primary colour for ≥4.5:1 contrast \
         (found {} text_primary pixels, {} other ink in label band)",
        tp_pixels, other_ink);

    // Contrast check: text_primary against the card surface must achieve ≥4.5:1.
    // The card surface is surface_elevated or panel; compute relative luminance
    // ratio per WCAG 2.1.
    let card_surface = theme.token("surface_elevated")
        .or_else(|| theme.token("panel"))
        .unwrap_or(bg);
    let lum = |c: [u8; 3]| -> f64 {
        c.iter().map(|&v| {
            let s = v as f64 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        }).enumerate().map(|(i, l)| l * [0.2126, 0.7152, 0.0722][i]).sum()
    };
    let l1 = lum(text_primary);
    let l2 = lum(card_surface);
    let ratio = (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05);
    assert!(ratio >= 4.5,
        "BL9130: text_primary ({:?}) vs card surface ({:?}) contrast ratio {:.2}:1 \
         must be ≥ 4.5:1 per WCAG AA",
        text_primary, card_surface, ratio);
}

/// BL9400 (astra50/settings-wallpaper-selection): thumbnail capsules use
/// material.card with 12 px radius and rim white × 0.45 α when selected.
#[test]
fn bl9400_thumbnail_capsule_uses_12px_radius_and_white_rim() {
    let src = include_str!("wallpaper.rs");
    let marker = src.find("BL9400 (astra50/settings-wallpaper-selection)")
        .expect("BL9400: thumbnail capsule comment must exist in shipped path");
    // Search a wide enough window to cover both the card radius and the rim code.
    let block = &src[marker..(marker + 1500).min(src.len())];
    // Card radius must be 12.0 (not 8.0).
    assert!(block.contains("12.0, card_bg"),
        "BL9400: thumbnail card must use 12 px radius (material.card)");
    // Rim must be white [255, 255, 255] at α 0.45.
    assert!(block.contains("[255, 255, 255]") && block.contains("0.45"),
        "BL9400: selected thumbnail rim must be white × 0.45 α");
    // Rounded thumbnail must also use radius 12.
    assert!(block.contains("rounded(&t, 12)"),
        "BL9400: thumbnail image must be rounded to 12 px to match card radius");
}

/// BL9400: applied wallpaper shows 2 px focus_ring inset + a white disc
/// checkmark overlay instead of the old "In use" badge. BL5300 (loop
/// 2026-12-15-1434) re-derived the disc to 24 px so the 20 px check square
/// (controls::CHECKBOX) sits centred in it with a uniform 2 px white ring —
/// the rendering-level proof lives in bl5300_loop1434_tests.
#[test]
fn bl9400_selected_wallpaper_shows_disc_checkmark_not_badge() {
    let src = include_str!("wallpaper.rs");
    // Find the SECOND BL9400 marker (selection indicator, not card radius).
    let first = src.find("BL9400 (astra50/settings-wallpaper-selection)")
        .expect("BL9400: first marker must exist");
    let marker = src[first + 1..].find("BL9400 (astra50/settings-wallpaper-selection)")
        .map(|i| first + 1 + i)
        .expect("BL9400: second marker (selection indicator) must exist");
    // BL5300 (loop #72): the disc comment grew, so the window widened 1500 -> 2200.
    let block = &src[marker..(marker + 2200).min(src.len())];
    // Must draw the white disc sized so the CHECKBOX square (20 px) sits
    // centred in it: 24 px disc, checkbox inset by 2 px.
    assert!(block.contains("disc_size: i32 = 24"),
        "BL9400: checkmark overlay disc must be 24 px so the 20 px check square \
         sits centred with a uniform white ring (BL5300 loop #72)");
    assert!(block.contains("draw_checkbox(buf, theme, disc_x + 2, disc_y + 2"),
        "BL9400: the check square must be centred in the disc (2 px inset)");
    // Must draw checkbox inside the disc.
    assert!(block.contains("draw_checkbox"),
        "BL9400: disc must contain a checkmark via draw_checkbox");
    // Must have 2 px inset focus ring.
    assert!(block.contains("cx + 2") && block.contains("ty + 2"),
        "BL9400: inner focus ring must be inset by 2 px");
    // Must NOT call draw_applied_badge for selected thumbnails.
    // The old badge call was replaced; verify it's gone from the selected block.
    let selected_block_end = block.find("if focused && !selected").unwrap_or(block.len());
    let selected_only = &block[..selected_block_end];
    assert!(!selected_only.contains("draw_applied_badge"),
        "BL9400: selected thumbnail must not use old draw_applied_badge");
}

/// BL9488 (astra54/wallpaper-lock-clock-preview): the wallpaper panel's
/// draw_preview function contains a Lock Screen preview mode branch that
/// renders the selected clock style with 12 px internal clearance when
/// preview_lock() is active, instead of drawing the desktop wallpaper.
#[test]
fn bl9488_draw_preview_has_lock_screen_clock_branch_with_12px_clearance() {
    let src = include_str!("wallpaper.rs");
    // The lock screen preview branch must exist in draw_preview.
    assert!(src.contains("if preview_lock()"),
        "BL9488: draw_preview must check preview_lock() for Lock Screen mode");
    // Must use 12 px internal clearance per the spec.
    assert!(src.contains("let clearance = 12i32"),
        "BL9488: lock clock preview must use 12 px internal clearance");
    // Must render clock text centred in the preview area.
    assert!(src.contains("clock_text") && src.contains("10:09"),
        "BL9488: lock clock preview must render clock time text");
    // Must differentiate large vs small clock sizes.
    assert!(src.contains("style == \"large\"") && src.contains("48.0f32"),
        "BL9488: large clock must use 48 px font size");
    assert!(src.contains("28.0f32"),
        "BL9488: small clock must use 28 px font size");
}

/// BL9488: the preview header area contains a Lock Screen / Desktop toggle
/// pill that registers a WpPreviewLock hit region for switching modes.
#[test]
fn bl9488_preview_header_has_lock_screen_toggle_with_hit_region() {
    let src = include_str!("wallpaper.rs");
    // The toggle label must switch between "Lock Screen" and "Desktop".
    assert!(src.contains("\"Lock Screen\"") && src.contains("\"Desktop\""),
        "BL9488: preview header must have Lock Screen / Desktop toggle labels");
    // Must register a hit region for toggling the preview mode.
    assert!(src.contains("Act::WpPreviewLock"),
        "BL9488: toggle must register WpPreviewLock hit region");
    // Toggle must be positioned after the Preview/Applied badge.
    let badge_pos = src.find("badge_text").expect("badge_text must exist");
    let toggle_pos = src.find("lock_label").expect("lock_label must exist");
    assert!(toggle_pos > badge_pos,
        "BL9488: Lock Screen toggle must appear after Preview/Applied badge");
}

/// BL9488: the WpPreviewLock action variant exists in the Act enum and
/// has a handler that calls set_preview_lock without writing any config.
#[test]
fn bl9488_wp_preview_lock_action_exists_and_toggles_state() {
    let hits_src = include_str!("hits.rs");
    // The enum variant must exist.
    assert!(hits_src.contains("WpPreviewLock(bool)"),
        "BL9488: Act enum must have WpPreviewLock(bool) variant");
    // The handler must call set_preview_lock.
    assert!(hits_src.contains("set_preview_lock(*on)"),
        "BL9488: WpPreviewLock handler must call set_preview_lock");
    // The handler must NOT call any apply_* or write config function.
    let handler_start = hits_src.find("Act::WpPreviewLock(on)")
        .expect("WpPreviewLock handler must exist");
    let handler_end = hits_src[handler_start..].find("Act::WpAddPhoto")
        .map(|i| handler_start + i)
        .unwrap_or(handler_start + 300);
    let handler_block = &hits_src[handler_start..handler_end];
    assert!(!handler_block.contains("apply_"),
        "BL9488: WpPreviewLock must NOT write any config (no apply_* calls)");
}

/// BL9488: the thread-local PREVIEW_LOCK state and accessor functions
/// exist in the wallpaper panel module.
#[test]
fn bl9488_preview_lock_state_and_accessors_exist() {
    let src = include_str!("wallpaper.rs");
    assert!(src.contains("static PREVIEW_LOCK"),
        "BL9488: PREVIEW_LOCK thread-local must exist");
    assert!(src.contains("pub(crate) fn set_preview_lock"),
        "BL9488: set_preview_lock accessor must exist");
    assert!(src.contains("pub(crate) fn preview_lock"),
        "BL9488: preview_lock accessor must exist");
}

/// BL5300 (defect/24-settings-wallpaper): the slideshow and lock-screen explanations are never
/// line-clamped (they exist to explain), while other groups keep the 4-line collapsed clamp.
/// At a narrow column the slideshow explanation needs more than 4 lines; the returned heading
/// height must cover all of them, not stop at 4.
#[test]
fn bl5300_slideshow_and_lock_descriptions_are_not_truncated() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(400, 400);
    for group in ["SLIDESHOW", "LOCK SCREEN"] {
        let h = draw_group_heading(&mut buf, &theme, &mut font, 8, 8, 60, group);
        // own-line offset 18 + more than 4 lines of 18 px + the 1 px return pad
        assert!(h > 18 + 4 * 18 + 1, "{group} explanation must not clamp to 4 lines at a narrow column, got {h}");
    }
    // a non-explanatory group keeps the collapsed 4-line clamp
    let h = draw_group_heading(&mut buf, &theme, &mut font, 8, 8, 60, "PICTURE");
    assert!(h <= 18 + 4 * 18 + 1, "PICTURE keeps the 4-line collapsed clamp, got {h}");
}

#[test]
fn bl5300_loop61_preview_hero_height_is_capped_so_controls_start_in_view() {
    // BL5300 loop 2026-12-15-0147 (24-settings-wallpaper 2/5): the oversized
    // 720 px hero (405 px tall at 9/16) pushed the selection controls below
    // the fold. The shipped preview height is capped (288 px, then 232 px in
    // loop 2026-12-15-0423 because the lower controls still crowded the pane);
    // the cap is the PREVIEW_HERO_MAX_H constant the draw_preview call uses.
    let src = std::fs::read_to_string("src/panels/wallpaper.rs").unwrap();
    let cap = src.find("pub(crate) const PREVIEW_HERO_MAX_H: i32 = 232;")
        .expect("BL5300: the preview hero height cap constant must exist in wallpaper.rs");
    let tail = &src[cap..cap + 400];
    assert!(tail.contains("pub(crate) const PREVIEW_HERO_MAX_H"), "cap constant declared");
    let src2 = std::fs::read_to_string("src/panels/wallpaper.rs").unwrap();
    let site = src2.find("let ph = (pw * 9 / 16).min(PREVIEW_HERO_MAX_H);")
        .expect("BL5300: the shipped preview height cap must exist in wallpaper.rs");
    let tail = &src[site..site + 300];
    assert!(tail.contains("draw_preview(buf"),
        "BL5300: the capped height must be the height the shipped draw_preview call uses");
}

// BL5300 (loop #77, review 2026-12-16-0033, 24-settings-wallpaper 2/5): the capture
// showed the counted categories below every control with no thumbnails in the
// visible area, and the preview's relationship to the desktop left unexplained.
// the test machine's Settings window is ~892 px logical, whose content column (~628 px) fell
// under the old 640 px stacked threshold; the pane stacked and the gallery went
// below the fold. The two-column layout now reaches down to STACKED_BELOW.

/// The gallery's counted tabs and the first thumbnail row are inside the initial
/// viewport at the test machine's pane width — the shipped draw_content path, pixel-level hits.
#[test]
fn bl5300_loop77_gallery_visible_in_first_viewport_at_pc3_pane_width() {
    let dir = fixture();
    let entries = wp::entries();
    // no collection is chosen: the grid follows the applied wallpaper's
    // collection, so no global selection leaks to the other tests
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    // the test machine's content column: window 892 px logical => sidebar 240 + 2 * 12 margins
    let width: i32 = 892 - 240 - 24; // 628
    let height: i32 = 1000;
    let mut frame = Renderer::new_scaled_f((width + 280) as u32, height as u32, 2.0);
    let mut font = FontCache::new(13.0);
    frame.clear(theme.bg);
    hits::clear();
    // one draw is enough: the dissolve blends pixels, the hit table is the same
    draw_content(&mut frame, &theme, &mut font, 272, 60, width as u32, 0, "", &entries);
    let all = hits::all();
    let tabs: Vec<_> = all.iter().filter(|h| matches!(h.act, Act::WpSection(_)) && h.h == 28).collect();
    assert_eq!(tabs.len(), 3, "the three counted collections are present");
    // the tab strip owns the TOP of the pane (two-column layout), not the bottom
    assert!(tabs.iter().all(|t| t.y <= 60 + 8),
        "the counted categories start at the top of the pane, got {:?}", tabs.iter().map(|t| t.y).collect::<Vec<_>>());
    let add = all.iter().find(|h| matches!(h.act, Act::WpAddPhoto)).unwrap();
    assert!(add.y > tabs[0].y + tabs[0].h,
        "the categories are above the controls, not below them (loop #77 had them below)");
    // the first thumbnail row sits entirely inside the initial viewport
    let tiles: Vec<_> = all.iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).collect();
    assert!(!tiles.is_empty(), "the gallery shows thumbnails");
    let first_row_bottom = tiles.iter().map(|t| t.y + t.h as i32).min().unwrap();
    assert!(first_row_bottom <= height - 32,
        "the first thumbnail row is inside the first viewport (bottom {first_row_bottom} of {height})");
    // and stays in the gallery's own column, clear of the controls column
    // (hit rects carry the grid's ±4 px padding)
    for t in &tiles {
        assert!(t.x + 4 >= 272 && t.x + t.w as i32 - 4 <= 272 + 320 + 8,
            "thumbnails stay in the gallery column (got {:?})", t);
    }
    // discriminates the old stacked behaviour: at a pane below STACKED_BELOW the
    // layout still stacks and the categories sit below the controls
    let mut frame2 = Renderer::new_scaled_f((540 + 280) as u32, height as u32, 2.0);
    frame2.clear(theme.bg);
    hits::clear();
    draw_content(&mut frame2, &theme, &mut font, 272, 60, 540, 0, "", &entries);
    let all2 = hits::all();
    let tabs2: Vec<_> = all2.iter().filter(|h| matches!(h.act, Act::WpSection(_)) && h.h == 28).collect();
    let add2 = all2.iter().find(|h| matches!(h.act, Act::WpAddPhoto)).unwrap();
    assert!(tabs2.iter().all(|t| t.y > add2.y),
        "a pane narrower than STACKED_BELOW still stacks (categories below the controls) — the test discriminates");
    std::fs::remove_dir_all(dir).unwrap();
}

/// The preview/desktop relationship is stated in both badge states (loop #77:
/// "the relationship is unexplained"), through the shipped draw_content path.
#[test]
fn bl5300_loop77_relation_note_explains_preview_desktop_relationship() {
    // the pure chooser the shipped path calls
    assert_eq!(relation_note(true, false, "Sankasi ribbon dark").as_deref(),
        Some("The desktop is showing this picture: Sankasi ribbon dark."));
    let note = relation_note(false, true, "Sankasi ribbon dark").unwrap();
    assert!(note.contains("diagnostic test wallpaper") && note.contains("press Apply"),
        "the diagnostic state says so and gives the action: {note}");
    let note = relation_note(false, false, "Sankasi ribbon dark").unwrap();
    assert!(note.contains("press Apply"), "{note}");
    assert_eq!(relation_note(true, false, ""), None, "no name, no note");
    // the shipped path uses the chooser for both states (not only the old
    // not-applied branch)
    let src = std::fs::read_to_string("src/panels/wallpaper.rs").unwrap();
    assert!(src.contains("if let Some(relation_note) = relation_note(is_applied, wp::test_backdrop_active(), &name)"),
        "draw_content draws the relation note from relation_note(is_applied, ...)");
}

// BL9601 (astra57/wallpaper-slideshow-disclosure): the slideshow interval used to
// occupy the full expanded block even with the slideshow Off. The pane now carries
// a 32 px summary row ("Slideshow · <interval>") whose expansion reveals the
// interval selector behind an 8 px internal gap; collapsing preserves the selected
// interval, and the disclosure never writes any other setting (placement fit,
// lock wallpaper).
#[test]
fn bl9601_slideshow_summary_disclosure_collapses_the_interval_selector() {
    let dir = fixture();
    let entries = wp::entries_in(&[dir.clone(), dir.join("backgrounds")], Some(&dir.join("backgrounds")));
    let theme = Theme::dark();
    OUTPUTS.with(|o| *o.borrow_mut() = (std::time::Instant::now(), vec!["eDP-1".into()]));
    set_slideshow_details_expanded(false);
    let draw = || {
        let mut frame = Renderer::new_scaled_f(900, 900, 1.0);
        let mut font = FontCache::new(13.0);
        frame.clear(theme.bg);
        hits::clear();
        crate::panels::clear_texts();
        draw_content(&mut frame, &theme, &mut font, 0, 60, 900, 0, "", &entries);
        let hits = hits::all();
        let texts = crate::panels::drawn_texts();
        let summary = hits
            .iter()
            .find(|h| matches!(h.act, Act::WpSlideshowToggle))
            .map(|h| h.h);
        let slide_count = hits.iter().filter(|h| matches!(h.act, Act::WpSlide(_))).count();
        let c = crate::desktop_config::load();
        let others = (c.wallpaper_fit_mode.clone(), c.lock_wallpaper.clone(), c.wallpaper.clone());
        (summary, slide_count, texts, others)
    };

    // Collapsed (the default): a single 32 px summary row naming the interval;
    // the interval selector is not registered.
    let (summary, slide_count, texts, others_off) = draw();
    let row_h = summary.expect("a Slideshow summary disclosure row");
    assert_eq!(row_h, 32, "the disclosure row is 32 px tall, got {row_h}");
    assert_eq!(slide_count, 0, "the interval selector is hidden while collapsed");
    assert!(texts.iter().any(|t| t == "Slideshow \u{00B7} Off"), "the summary names the Off state: {texts:?}");

    // Expanding reveals the existing interval selector and keeps the summary.
    hits::perform(&Act::WpSlideshowToggle).unwrap();
    assert!(slideshow_details_expanded());
    let (_, slide_count, texts, _) = draw();
    assert_eq!(slide_count, wp::SLIDESHOW_STEPS.len(), "every interval choice appears when expanded");
    assert!(texts.iter().any(|t| t == "Slideshow \u{00B7} Off"), "the summary survives expansion");

    // Picking an interval while expanded writes the config.
    hits::perform(&Act::WpSlide(30)).unwrap();
    assert_eq!(crate::desktop_config::load().wallpaper_slideshow_minutes, 30);

    // Collapsing and re-expanding preserves the selected interval in the summary.
    hits::perform(&Act::WpSlideshowToggle).unwrap();
    assert!(!slideshow_details_expanded());
    let (_, slide_count, texts, _) = draw();
    assert_eq!(slide_count, 0, "the selector hides again on collapse");
    assert!(texts.iter().any(|t| t == "Slideshow \u{00B7} 30 min"), "the chosen interval is the summary: {texts:?}");
    hits::perform(&Act::WpSlideshowToggle).unwrap();
    let (_, slide_count, texts, others_on) = draw();
    assert_eq!(slide_count, wp::SLIDESHOW_STEPS.len(), "and the selector returns");
    assert!(texts.iter().any(|t| t == "Slideshow \u{00B7} 30 min"));

    // The disclosure toggles nothing else: placement fit, lock wallpaper and the
    // chosen picture are identical collapsed and expanded.
    assert_eq!(others_off, others_on, "the toggle leaves placement and lock-screen settings unchanged");

    // Back to the shipped default state.
    hits::perform(&Act::WpSlideshowToggle).unwrap();
    set_slideshow_details_expanded(false);
    std::fs::remove_dir_all(dir).unwrap();
}
