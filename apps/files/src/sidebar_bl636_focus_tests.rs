//! Actual Places/Storage rendering, keyboard focus and premultiplied sidebar pixels.
use super::*;
use crate::{controls, focusnav::FilesFocus};
use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb};

fn fixture(selected: usize) -> Sidebar {
    let mut sidebar = Sidebar::new();
    sidebar.places = vec![
        Place {
            label: "Home".into(),
            path: "/tmp/bl636-home".into(),
        },
        Place {
            label: "Documents".into(),
            path: "/tmp/bl636-documents".into(),
        },
    ];
    sidebar.builtin_places = 2;
    // BL3948: the storage block is drawn only with an extra drive (the System row then leads it): one USB drive
    sidebar.drives = vec![crate::drives::Drive { label: "USB".into(), mount_point: "/media/me/USB".into(), total_bytes: 8_000_000_000, free_bytes: 4_000_000_000, is_removable: true, object_path: String::new(), is_mounted: true, device_path: "/dev/sdb1".into() }];
    sidebar.sftp_connections.clear();
    sidebar.smb_connections.clear();
    sidebar.system_space = (100_000_000, 40_000_000);
    sidebar.selected = selected;
    sidebar
}

fn focused(
    width: u32,
    scale: f32,
    selected: usize,
    theme: &Theme,
) -> (Renderer, Sidebar, FilesFocus, controls::Hit, Vec<u32>) {
    let sidebar = fixture(selected);
    crate::layout::set_window_w(1280);
    crate::layout::set_sidebar_w(width as i64);
    let mut frame = Renderer::new_scaled_f(width + 400, 600, scale);
    frame.clear(theme.panel);
    controls::clear();
    sidebar.draw(
        &mut frame,
        theme,
        &mut FontCache::new(13.0),
        &mut sankasi_toolkit::icons::IconCache::new(),
        28,
        width,
        None,
    );
    let label = if selected == 0 { "Home" } else { "System" };
    let hit = controls::all()
        .into_iter()
        .find(|h| matches!(&h.act, controls::Act::Place(_,name) if name == label))
        .unwrap();
    let mut focus = FilesFocus::new();
    focus.sync();
    assert!(focus.fm.focus_key(&format!("{:?}", hit.act)));
    focus.fm.focus_visible = true;
    let before = frame.pixels().to_vec();
    focus.draw_focus_ring(&mut frame, theme);
    (frame, sidebar, focus, hit, before)
}

#[test]
fn bl636_places_and_storage_focus_has_no_exposed_corner_fragments() {
    for mut theme in [Theme::dark(), Theme::light()] {
        theme.x.insert("focus_ring".into(), [17, 230, 201]);
        for width in [200, 232, 320] {
            for scale in [1.0, 1.25, 2.0] {
                for selected in [0, 2] {
                    let (frame, _, _, hit, before) = focused(width, scale, selected, &theme);
                    let (pw, _) = frame.size_px();
                    // BL4446 (design): the outline sits outside the visible row (inset 4, 2 in the hit), up to FOCUS_OUTLINE_EXTENT off it
                    let e = sankasi_toolkit::focus::FOCUS_OUTLINE_EXTENT;
                    let (left, top) = ((hit.x as f32 + 4.0 - e) * scale, (hit.y as f32 + 2.0 - e) * scale);
                    let (right, bottom) = (
                        ((hit.x + hit.w) as f32 - 4.0 + e) * scale,
                        ((hit.y + hit.h) as f32 - 2.0 + e) * scale,
                    );
                    let mut changed = 0;
                    let mut escaped = 0;
                    for (i, (&old, &new)) in before.iter().zip(frame.pixels()).enumerate() {
                        if old == new {
                            continue;
                        }
                        changed += 1;
                        let (x, y) = ((i as u32 % pw) as f32 + 0.5, (i as u32 / pw) as f32 + 0.5);
                        if x < left || x > right || y < top || y > bottom {
                            escaped += 1;
                        }
                    }
                    assert!(changed > 20, "keyboard focus must remain visible");
                    assert_eq!(escaped, 0, "focus paints outside the visible row and its outline: width={width}, scale={scale}, row={selected}");
                    // the outline's outer edge is concentric with the row's corners
                    let radius =
                        (sankasi_toolkit::controls::spec::radius("sidebar_item") - 4.0 + e) * scale;
                    for (cx, cy, sx, sy) in [
                        (left + radius, top + radius, -1.0, -1.0),
                        (right - radius, top + radius, 1.0, -1.0),
                        (left + radius, bottom - radius, -1.0, 1.0),
                        (right - radius, bottom - radius, 1.0, 1.0),
                    ] {
                        for dy in 0..radius.ceil() as i32 {
                            for dx in 0..radius.ceil() as i32 {
                                let x = (cx + sx * (dx as f32 + 0.5)).floor() as u32;
                                let y = (cy + sy * (dy as f32 + 0.5)).floor() as u32;
                                let d = ((x as f32 + 0.5 - cx).powi(2)
                                    + (y as f32 + 0.5 - cy).powi(2))
                                .sqrt();
                                if d > radius + 0.55 {
                                    let i = (y * pw + x) as usize;
                                    assert_eq!(frame.pixels()[i], before[i], "focus leaks beyond a rounded corner at {x},{y}, scale={scale}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if let Ok(dir) = std::env::var("SANKASI_BL636_REVIEW_DIR") {
        for theme in [Theme::dark(), Theme::light()] {
            write_review(std::path::Path::new(&dir), &theme);
        }
    }
}

#[test]
fn bl636_places_and_storage_keep_the_same_focus_on_frosted_surfaces() {
    for mut theme in [Theme::dark(), Theme::light()] {
        theme.x.insert("focus_ring".into(), [17, 230, 201]);
        let focus_colour = sankasi_toolkit::controls::focus_ring_outer(&theme);
        for width in [200, 232, 320] {
            for scale in [1.0, 1.25, 2.0] {
                for selected in [0, 2] {
                    let (mut frame, sidebar, focus, hit, _) =
                        focused(width, scale, selected, &theme);
                    let expected: Vec<usize> = frame
                        .pixels()
                        .iter()
                        .enumerate()
                        .filter_map(|(i, p)| (*p == rgb_to_u32(focus_colour)).then_some(i))
                        .collect();
                    assert!(
                        expected.len() > 20,
                        "a real focus ring has solid visible pixels"
                    );
                    crate::vibrant::matte_sidebar_with_focus(
                        &mut frame,
                        &theme,
                        &mut FontCache::new(13.0),
                        &mut sankasi_toolkit::icons::IconCache::new(),
                        &sidebar,
                        &focus,
                    );
                    // (above the row's keyboard outline, which reaches hit.y - 4: BL4446)
                    let padding = (frame.px(hit.y - 8) as u32 * frame.size_px().0
                        + frame.px(width as i32 / 2) as u32)
                        as usize;
                    assert_eq!(frame.pixels()[padding], 0,
                        "default section padding must retain the frosted backdrop, not an opaque card");
                    for i in expected {
                        let pixel = frame.pixels()[i];
                        let alpha = (pixel >> 24) as u8;
                        let rgb = u32_to_rgb(pixel);
                        let over = [0, 1, 2].map(|c| {
                            (rgb[c] as u32 + theme.panel[c] as u32 * (255 - alpha as u32) / 255)
                                .min(255) as u8
                        });
                        assert_eq!(over, focus_colour, "frosted rendering lost keyboard focus: width={width}, scale={scale}, row={selected}");
                    }
                }
            }
        }
    }
}

fn write_review(dir: &std::path::Path, theme: &Theme) {
    std::fs::create_dir_all(dir).unwrap();
    let files = tempfile::tempdir().unwrap();
    for name in ["Documents", "Pictures"] {
        std::fs::create_dir(files.path().join(name)).unwrap();
    }
    for name in ["notes.txt", "project.txt", "readme.txt"] {
        std::fs::write(files.path().join(name), "review fixture\n").unwrap();
    }
    let mut sidebar = fixture(0);
    sidebar.places[0].path = files.path().to_owned();
    let mut model = crate::model::FileModel::new();
    model.navigate_to(files.path().to_str().unwrap());
    crate::layout::set_sidebar_w(232);
    let mut frame = Renderer::new_scaled_f(960, 720, 1.25);
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    icons.set_scale(frame.scale());
    crate::draw_frame(
        &mut frame,
        theme,
        &mut font,
        &mut icons,
        &model,
        &sidebar,
        &crate::toolbar::Toolbar::new(),
        &crate::view::ContentView::new(),
    );
    let mut focus = FilesFocus::new();
    focus.sync();
    let action = controls::Act::Place(files.path().to_string_lossy().into_owned(), "Home".into());
    assert!(focus.fm.focus_key(&format!("{action:?}")));
    focus.fm.focus_visible = true;
    focus.draw_focus_ring(&mut frame, theme);
    let label = if theme.dark { "dark" } else { "light" };
    save_png(
        &frame,
        &dir.join(format!("{label}-opaque.png")),
        theme,
        false,
    );
    crate::vibrant::matte_sidebar_with_focus(
        &mut frame, theme, &mut font, &mut icons, &sidebar, &focus,
    );
    save_png(
        &frame,
        &dir.join(format!("{label}-frosted.png")),
        theme,
        true,
    );
}

fn save_png(frame: &Renderer, path: &std::path::Path, theme: &Theme, matte: bool) {
    let (w, h) = frame.size_px();
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for (i, &pixel) in frame.pixels().iter().enumerate() {
        let a = if matte { pixel >> 24 } else { 255 };
        let colour = u32_to_rgb(pixel);
        // A checkerboard under the actual alpha layer exposes corner fragments.
        let background = if ((i as u32 % w) / 20 + (i as u32 / w) / 20) % 2 == 0 {
            theme.panel
        } else {
            theme.hover
        };
        for c in 0..3 {
            rgb.push((colour[c] as u32 + background[c] as u32 * (255 - a) / 255).min(255) as u8);
        }
    }
    let mut png = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
    png.set_color(png::ColorType::Rgb);
    png.set_depth(png::BitDepth::Eight);
    png.write_header().unwrap().write_image_data(&rgb).unwrap();
}

#[test]
fn bl636_explicit_sidebar_cards_keep_rounded_clipping() {
    for mut theme in [Theme::dark(), Theme::light()] {
        let card_colour = theme.accent;
        theme.x.insert("sidebar_card".into(), card_colour);
        for selected in [0, 2] {
            let sidebar = fixture(selected);
            let mut frame = Renderer::new_scaled_f(632, 600, 1.25);
            frame.clear(theme.panel);
            controls::clear();
            sidebar.draw(
                &mut frame,
                &theme,
                &mut FontCache::new(13.0),
                &mut sankasi_toolkit::icons::IconCache::new(),
                28,
                232,
                None,
            );
            let label = if selected == 0 { "Home" } else { "System" };
            let hit = controls::all()
                .into_iter()
                .find(|h| matches!(&h.act, controls::Act::Place(_,name) if name == label))
                .unwrap();
            let at = |x, y| {
                frame.pixels()
                    [(frame.px(y) as u32 * frame.size_px().0 + frame.px(x) as u32) as usize]
            };
            assert_eq!(
                at(116, hit.y - 4),
                rgb_to_u32(card_colour),
                "an explicit card token still paints the section"
            );
            let top = hit.y - 8;
            // Both cards have two rows: Places, or System plus the No drives placeholder.
            // BL5588: the storage card keeps its own 36 px two-line row pitch (STORAGE_ROW_H), the places card the 28 px one
            let bottom = top + (if selected == 0 { card_height(2) } else { storage_card_height(2) }) as i32 - 9;
            for (x, y) in [(12, top), (219, top), (12, bottom), (219, bottom)] {
                assert_eq!(
                    at(x, y),
                    rgb_to_u32(theme.panel),
                    "the optional card's outer corner stays clipped at {x},{y}"
                );
            }
        }
    }
}
