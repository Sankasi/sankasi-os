//! BL10056: Discover from the real cached catalogue.
use super::*;

pub(crate) fn save_png(buf: &Renderer, path: &str) {
    let (w, h) = buf.size_px();
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for p in buf.pixels() {
        rgb.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
    }
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
}

/// Premultiplied ARGB over a purple-to-teal backdrop, as the compositor shows a glass frame (without its blur).
pub(crate) fn over_backdrop(argb: &[u32], w: u32, h: u32) -> Renderer {
    let mut out = Renderer::new(w, h);
    for (i, (o, p)) in out.pixels_mut().iter_mut().zip(argb).enumerate() {
        let (x, y) = ((i as u32 % w) as f32 / w as f32, (i as u32 / w) as f32 / h as f32);
        let bg = [(120.0 * (1.0 - x)) as u32 + 20, (40.0 + 100.0 * y) as u32, (160.0 * x) as u32 + 60];
        let a = (p >> 24) & 0xFF;
        let c = |sh: u32, b: u32| (((p >> sh) & 0xFF) + b * (255 - a) / 255).min(255);
        *o = 0xFF00_0000 | c(16, bg[0]) << 16 | c(8, bg[1]) << 8 | c(0, bg[2]);
    }
    out
}


/// The small test catalogue on the curated Discover page (new_for_test opens the all-apps grid).
fn home_state() -> StoreState {
    let mut s = StoreState::new_with_games_for_test();
    s.discover_all = false;
    assert!(s.home_visible());
    s
}

fn out_dir() -> Option<String> {
    std::env::var("BL10056_OUT").ok()
}

/// Draw Discover at `w` x `h` (a tall frame shows the whole page) and return what the sections drew.
fn discover(state: &StoreState, theme: &Theme, w: u32, h: u32, png: &str) -> (Vec<String>, Vec<crate::v3_sections_draw::DrawnTile>) {
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(w, h);
    draw_frame(&mut buf, theme, &mut font, state);
    if let Some(out) = out_dir() {
        save_png(&buf, &format!("{out}/{png}.png"));
    }
    crate::v3_sections_draw::last_drawn()
}

fn assert_full_sections(headers: &[String], tiles: &[crate::v3_sections_draw::DrawnTile], min_sections: usize, min_tiles: usize) {
    assert!(headers.len() >= min_sections, "at least {min_sections} sections, drew {headers:?}");
    for h in headers {
        let in_section: Vec<_> = tiles.iter().filter(|t| &t.section == h).collect();
        assert!(in_section.len() >= min_tiles, "section {h} has {} tiles: {in_section:?}", in_section.len());
    }
    for t in tiles {
        assert!(!t.name.trim().is_empty(), "a tile without a name: {t:?}");
        assert!(!t.subtitle.trim().is_empty(), "a tile without its line of description: {t:?}");
        assert!(!t.button.trim().is_empty(), "a tile without its Get/Open label: {t:?}");
        assert!(headers.contains(&t.section), "a tile under a header that was not drawn: {t:?}");
    }
}

/// BL10056 (owner P0, "why does the App Store not have anything?"): with the real cached Flathub catalogue, Discover shows at
/// least four titled sections of at least six tiles each, every tile with its name, its line, its capsule and a real icon.
#[test]
fn bl10056_the_real_catalogue_fills_discover_with_sections_of_apps() {
    let cache = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".cache/sankasi-store/flathub-appstream.xml.gz");
    if !cache.exists() {
        eprintln!("BL10056: no cached Flathub catalogue at {}, skipped", cache.display());
        return;
    }
    let state = StoreState::new();
    assert!(state.catalog.len() > 1000, "the cached catalogue loaded: {}", state.catalog.len());
    let sections = state.v3_sections();
    assert!(sections.len() >= 4, "sections: {:?}", sections.iter().map(|s| s.title).collect::<Vec<_>>());
    for (n, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        // the whole page: every section with apps is drawn, each full
        let (headers, tiles) = discover(&state, &theme, 1200, 2600, &format!("bl10056-page-{n}"));
        assert_full_sections(&headers, &tiles, 4, 6);
        assert_eq!(headers.len(), sections.len(), "every section with apps is drawn");
        let with_icon = tiles.iter().filter(|t| t.icon).count();
        assert_eq!(with_icon, tiles.len(), "every tile shows an icon: {:?}", tiles.iter().filter(|t| !t.icon).collect::<Vec<_>>());
        // the default window: the first section is on screen under the hero, whole
        let (headers, tiles) = discover(&state, &theme, 1200, 800, &format!("bl10056-window-{n}"));
        assert!(!headers.is_empty(), "the first section shows in the default window");
        assert!(tiles.len() >= 3, "the default window shows tiles: {tiles:?}");
    }
    let names: Vec<&str> = sections[0].apps.iter().map(|a| a.name.as_str()).collect();
    assert!(!names.iter().any(|n| n.starts_with(|c: char| c.is_ascii_digit())), "Editors' Choice is not the alphabet's first entries: {names:?}");
}

/// A section with no apps is not drawn: no header without tiles, no empty placeholder block (the test catalogue has few apps).
#[test]
fn bl10056_a_section_without_apps_is_left_out() {
    let state = home_state();
    let sections = state.v3_sections();
    assert!(!sections.is_empty(), "the test catalogue fills at least one section");
    assert!(sections.iter().all(|s| !s.apps.is_empty()));
    let (headers, tiles) = discover(&state, &Theme::dark(), 1200, 2600, "bl10056-sample");
    assert_eq!(headers.len(), sections.len());
    for h in &headers {
        assert!(tiles.iter().any(|t| &t.section == h), "header {h} drawn without tiles");
    }
    for t in &tiles {
        assert!(!t.name.is_empty() && !t.subtitle.is_empty() && !t.button.is_empty(), "{t:?}");
    }
    // a catalogue with no Games has no Games section
    if !state.catalog.all_by_name().iter().any(|a| a.categories.iter().any(|c| c == "Game" || c == "Games")) {
        assert!(!headers.iter().any(|h| h == "Games"));
    }
}

/// A click on a tile opens that app's page; the section geometry the clicks use is the one drawn.
#[test]
fn bl10056_a_tile_click_opens_the_app_it_shows() {
    let mut state = home_state();
    let (_, tiles) = discover(&state, &Theme::dark(), 1200, 2600, "bl10056-click");
    let t = tiles.first().expect("a tile").clone();
    let app = state.v3_sections().iter().flat_map(|s| s.apps.clone()).find(|a| a.name.trim() == t.name.trim_end_matches('\u{2026}')).expect("the drawn app");
    let (x, y, _, h) = t.rect;
    state.handle_click(x + 8, y + h / 2, 1200);
    assert_eq!(state.selected_app.as_ref().map(|a| a.package_name.clone()), Some(app.package_name), "the tile opened its app");
}

/// The page scrolls to its last section, and the last section then draws whole above the footer.
#[test]
fn bl10056_the_page_scrolls_to_the_last_section() {
    let mut state = home_state();
    let sections = state.v3_sections();
    let counts: Vec<usize> = sections.iter().map(|s| s.apps.len()).collect();
    let (w, h) = (1200u32, 700u32);
    while state.scroll_v3_discover(400, w, h) {}
    let (headers, tiles) = discover(&state, &Theme::dark(), w, h, "bl10056-scrolled");
    let last = sections.last().unwrap().title;
    assert!(headers.iter().any(|x| x == last), "the last section's header shows at the bottom: {headers:?}");
    let shown = crate::v3_sections::shown(counts[counts.len() - 1], w);
    assert_eq!(tiles.iter().filter(|t| t.section == last).count(), shown, "the last section draws all its tiles");
    for t in &tiles {
        assert!(t.rect.1 + t.rect.3 <= h as i32 - 40, "a tile under the footer: {t:?}");
    }
}

/// Design rule (no glass on bodies): only the sidebar is a frosted region; the content area is not declared a card region (on the test machine the
/// frost covered the Discover cards' text).
#[test]
fn bl10056_the_store_body_is_not_a_glass_region() {
    let src = include_str!("main.rs");
    let code: String = src.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    let main_loop = &code[..code.find("fn compose(").unwrap()];
    assert!(!main_loop.contains("regions.extend(design::card_vibrancy_regions"), "the content area must not be a vibrancy region");
}

/// While the catalogue loads, grey tiles hold the sections' places (no blank page, no layout jump when the apps arrive).
#[test]
fn bl10056_loading_shows_skeleton_tiles_at_the_section_places() {
    let mut s = StoreState::new_for_test();
    s.discover_all = false;
    s.catalog = crate::store_core::catalog::Catalog::new(Vec::new());
    s.catalog_status.refreshing = true;
    assert!(s.is_loading());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let (w, h) = (1200u32, 900u32);
    let mut buf = Renderer::new(w, h);
    crate::v3_discover::draw(std::time::Instant::now(), &mut buf, &theme, &mut font, 0, 0, w, h, &s);
    let top = crate::v3_sections::tops(&[6], w, -s.v3_notice_shift())[0];
    let (x, y, tw, th) = crate::v3_sections::tile_rect(0, w, top);
    let bg = buf.pixels()[((y - 30) as u32 * w + (x + tw / 2) as u32) as usize];
    let inked = (y + 4..y + th - 4).flat_map(|py| (x + 4..x + tw - 4).map(move |px| (px, py))).filter(|&(px, py)| buf.pixels()[(py as u32 * w + px as u32) as usize] != bg).count();
    assert!(inked > (tw * th / 4) as usize, "the first tile's place shows a skeleton ({inked} px)");
}

/// See All on a category section opens that category; on Editors' Choice it opens every app.
#[test]
fn bl10056_see_all_opens_the_section_category() {
    let w = 1200u32;
    let mut s = home_state();
    let sections = s.v3_sections();
    let counts: Vec<usize> = sections.iter().map(|x| x.apps.len()).collect();
    let tops = crate::v3_sections::tops(&counts, w, -s.v3_notice_shift());
    for (i, sec) in sections.iter().enumerate() {
        let mut s2 = home_state();
        let (x, y, bw, bh) = crate::v3_sections::see_all_rect(w, tops[i]);
        s2.handle_click(x + bw / 2, y + bh / 2, w);
        match crate::v3_sections::see_all_category(sec.title) {
            Some(_) => assert!(s2.selected_category.is_some() || s2.discover_all, "{}: See All opened a list", sec.title),
            None => assert!(s2.discover_all, "{}: See All opens every app", sec.title),
        }
    }
    let _ = &mut s;
}

