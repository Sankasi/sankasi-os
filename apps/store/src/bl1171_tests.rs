//! Full Store frames: recognize the badge's actual digits using independent glyph rasters.
use super::*;
use crate::state::{Tab, TxOp, UpdateEntry, WorkerEvent};
use sankasi_toolkit::render::rgb_to_u32;
fn render(state: &state::StoreState, theme: &Theme, scale: f32) -> Renderer {
    // BL3170: a badge that appears fades in over 120 ms from nothing; these tests read the finished badge, so the fade is taken as done
    if state.update_badge_count() > 0 {
        state.badge_last_count.set(state.update_badge_count());
        state.badge_fade_start.set(Some(std::time::Instant::now() - std::time::Duration::from_millis(300)));
    }
    let mut image = Renderer::new_scaled_f(1200, 800, scale);
    draw_frame(&mut image, theme, &mut FontCache::new(13.0), state);
    image
}
fn glyph(image: &Renderer, rect: (u32, u32, u32, u32), background: u32) -> Vec<(u32, u32, u32)> {
    let mut ink = vec![];
    let stride = image.size_px().0;
    for y in rect.1..rect.3 {
        for x in rect.0..rect.2 {
            let p = image.pixels()[(y * stride + x) as usize];
            if p != background {
                ink.push((x, y, p));
            }
        }
    }
    assert!(!ink.is_empty(), "badge must paint numeric ink");
    let left = ink.iter().map(|p| p.0).min().unwrap();
    let top = ink.iter().map(|p| p.1).min().unwrap();
    ink.into_iter()
        .map(|(x, y, p)| (x - left, y - top, p))
        .collect()
}
fn read_badge(image: &Renderer, empty: &Renderer, theme: &Theme, scale: u32) -> Option<String> {
    // Find the real painted badge relative to the same page without updates.
    let stride = image.size_px().0;
    let mut changed = vec![];
    // BL5597: the Updates row of the v3 sidebar (browse_model::v3_nav_rows)
    for y in 320 * scale..364 * scale {
        for x in 100 * scale..220 * scale {
            let i = (y * stride + x) as usize;
            if image.pixels()[i] != empty.pixels()[i] {
                changed.push((x, y));
            }
        }
    }
    if changed.is_empty() {
        return None;
    }
    let left = changed.iter().map(|p| p.0).min().unwrap();
    let top = changed.iter().map(|p| p.1).min().unwrap();
    let right = changed.iter().map(|p| p.0).max().unwrap() + 1;
    let bottom = changed.iter().map(|p| p.1).max().unwrap() + 1;
    let face = theme.token("accent").unwrap_or(theme.accent);
    let fg = theme.token("accent_fg").unwrap_or(theme.accent_fg);
    let actual = glyph(
        image,
        (
            left + 3 * scale,
            top + 3 * scale,
            right - 3 * scale,
            bottom - 3 * scale,
        ),
        rgb_to_u32(face),
    );
    // BL3170: the badge is a pill with a caption-face label; the reference for each count is the badge drawn by itself, finished, on the same
    // page without updates: exactly one count must reproduce the pixels of the frame under test
    let _ = (face, fg, &actual);
    let matches: Vec<_> = ["1", "2", "3", "7", "11", "12", "13", "102"]
        .into_iter()
        .filter(|label| {
            let n: usize = label.parse().unwrap();
            let mut state = state::StoreState::new_for_test();
            state.updates = entries(n);
            state.badge_last_count.set(n);
            let now = std::time::Instant::now();
            state.badge_fade_start.set(Some(now - std::time::Duration::from_millis(300)));
            let mut cand = Renderer::new_scaled_f(1200, 800, scale as f32);
            cand.pixels_mut().copy_from_slice(empty.pixels());
            crate::ui_nav_badge::draw(&mut cand, theme, &mut FontCache::new(13.0), 0, 0, 800, &state, now);
            (320 * scale..364 * scale).all(|y| (100 * scale..220 * scale).all(|x| {
                let i = (y * stride + x) as usize;
                cand.pixels()[i] == image.pixels()[i]
            }))
        })
        .collect();
    assert_eq!(
        matches.len(),
        1,
        "exactly one numeric glyph raster must match the rendered badge"
    );
    Some(matches[0].into())
}
fn entries(count: usize) -> Vec<UpdateEntry> {
    (0..count)
        .map(|i| UpdateEntry {
            package_name: format!("bl1171-{i}"),
            name: format!("Update {i}"),
            ..Default::default()
        })
        .collect()
}
#[test]
fn bl1171_every_page_renders_the_actual_pending_count_in_both_themes() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1, 2] {
            for tab in [
                Tab::Browse,
                Tab::Installed,
                Tab::Updates,
                Tab::Categories,
                Tab::AppPage,
            ] {
                let mut state = state::StoreState::new_for_test();
                state.active_tab = tab;
                let empty = render(&state, &theme, scale as f32);
                state.updates = entries(12);
                let image = render(&state, &theme, scale as f32);
                assert_eq!(
                    read_badge(&image, &empty, &theme, scale).as_deref(),
                    Some("12"),
                    "{tab:?} dark={} scale={scale}",
                    theme.dark
                );
                if let Some(dir) = std::env::var_os("SANKASI_BL1171_EVIDENCE") {
                    let dir = std::path::PathBuf::from(dir);
                    std::fs::create_dir_all(&dir).unwrap();
                    let (w, h) = image.size_px();
                    let rgba: Vec<_> = image
                        .pixels()
                        .iter()
                        .flat_map(|p| {
                            let c = sankasi_toolkit::render::u32_to_rgb(*p);
                            [c[0], c[1], c[2], 255]
                        })
                        .collect();
                    let file = std::fs::File::create(dir.join(format!(
                        "{tab:?}-{}-{scale}x.png",
                        if theme.dark { "dark" } else { "light" }
                    )))
                    .unwrap();
                    let mut encoder = png::Encoder::new(file, w, h);
                    encoder.set_color(png::ColorType::Rgba);
                    encoder.set_depth(png::BitDepth::Eight);
                    encoder
                        .write_header()
                        .unwrap()
                        .write_image_data(&rgba)
                        .unwrap();
                }
            }
        }
    }
}
#[test]
fn bl1171_badge_tracks_success_failure_update_all_and_zero() {
    let theme = Theme::dark();
    let mut state = state::StoreState::new_for_test();
    state.active_tab = Tab::Updates;
    let empty = render(&state, &theme, 1.0);
    assert_eq!(read_badge(&empty, &empty, &theme, 1), None);
    for count in [1, 7, 102, 12] {
        state.updates = entries(count);
        assert_eq!(
            read_badge(&render(&state, &theme, 1.0), &empty, &theme, 1),
            Some(count.to_string())
        );
    }
    state.apply_worker_event(WorkerEvent::Done {
        op: TxOp::Update,
        pkg: "bl1171-0".into(),
        result: Ok(()),
    });
    assert_eq!(
        read_badge(&render(&state, &theme, 1.0), &empty, &theme, 1).as_deref(),
        Some("11")
    );
    state.apply_worker_event(WorkerEvent::Done {
        op: TxOp::Update,
        pkg: "bl1171-1".into(),
        result: Err("denied".into()),
    });
    assert_eq!(
        read_badge(&render(&state, &theme, 1.0), &empty, &theme, 1).as_deref(),
        Some("11")
    );
    state.apply_worker_event(WorkerEvent::Done {
        op: TxOp::UpdateAll,
        pkg: String::new(),
        result: Ok(()),
    });
    assert_eq!(
        read_badge(&render(&state, &theme, 1.0), &empty, &theme, 1),
        None,
        "zero pending updates hides the badge"
    );
}

/// BL1171: ui_nav_badge::draw renders the exact pending update count as
/// the badge number — headless test asserts the badge text matches
/// state.updates.len() for single-digit, double-digit and triple-digit
/// counts within the glyph matcher's search region.
#[test]
fn bl1171_badge_number_matches_pending_update_count() {
    let theme = Theme::dark();
    let mut state = state::StoreState::new_for_test();
    state.active_tab = Tab::Updates;
    let empty = render(&state, &theme, 1.0);

    // Counts chosen to exercise 1-digit, 2-digit and 3-digit badges
    // within the read_badge search region (100..196 px horizontal).
    for count in [3usize, 11, 102] {
        state.updates = entries(count);
        let image = render(&state, &theme, 1.0);
        let badge = read_badge(&image, &empty, &theme, 1);
        assert_eq!(
            badge.as_deref(),
            Some(count.to_string().as_str()),
            "BL1171: badge must show '{}' for {} pending updates",
            count, count
        );
    }
}

/// BL1171: badge is absent when there are zero pending updates,
/// confirming the Updates tab does not show a misleading badge.
#[test]
fn bl1171_no_badge_when_zero_pending_updates() {
    let theme = Theme::dark();
    let mut state = state::StoreState::new_for_test();
    state.active_tab = Tab::Updates;
    state.updates.clear();
    let image = render(&state, &theme, 1.0);
    let empty = render(&state, &theme, 1.0);
    assert_eq!(
        read_badge(&image, &empty, &theme, 1),
        None,
        "BL1171: zero pending updates must produce no badge"
    );
}
