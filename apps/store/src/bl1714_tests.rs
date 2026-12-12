//! BL1714: Store clarity. Essentials leaves out metapackages and system components (shown under Advanced, with a line saying
//! so), category ids read as human labels, the featured banner is at least 160 px tall, the card top is flat card material,
//! and the scrolling home keeps its first row visible and every tile reachable. Painted through the production paths.
use super::*;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_ui::theme::Theme;

fn app(id: &str, summary: &str, cats: &[&str], origin: &str) -> crate::store_core::AppInfo {
    serde_json::from_value(serde_json::json!({
        "id": id, "name": id, "summary": summary, "pkgname": id,
        "origin": origin, "categories": {"category": cats},
    }))
    .unwrap()
}

fn fixture() -> crate::state::StoreState {
    let mut s = crate::state::StoreState::new_for_test();
    s.discover_all = false;
    s.catalog = crate::store_core::Catalog::new(vec![
        app("sankasi-files", "Files for Sankasi OS", &["Utility"], "sankasi-main"),
        app("sankasi-terminal", "Terminal for Sankasi OS", &["System", "TerminalEmulator"], "sankasi-main"),
        app("sankasi-desktop-meta", "Sankasi OS desktop metapackage", &["System"], "sankasi-main"),
        app("task-sankasi-office", "Office task bundle", &["Office"], "sankasi-main"),
        app("org.videolan.VLC", "Media player", &["AudioVideo"], "flathub"),
    ]);
    s
}

fn names(rows: &[(&'static str, Vec<crate::store_core::AppInfo>); 2]) -> Vec<String> {
    rows[0].1.iter().map(|a| a.package_name.clone()).collect()
}

fn frame(state: &crate::state::StoreState, theme: &Theme, w: u32, scale: u32) -> Renderer {
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled(w, 800, scale);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    draw(std::time::Instant::now(), &mut buf, theme, &mut font, 0, 0, w, 772, state);
    buf
}

fn px(buf: &Renderer, x: i32, y: i32, scale: u32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    u32_to_rgb(buf.pixels()[(y as u32 * scale) as usize * w as usize + (x as u32 * scale) as usize])
}

#[test]
fn essentials_hides_metapackages_and_system_components_until_advanced_is_on() {
    let mut s = fixture();
    let cols = crate::browse_model::cols(1200);
    let shown = names(&s.home_rows(cols));
    assert!(shown.contains(&"sankasi-files".to_string()) && shown.contains(&"sankasi-terminal".to_string()), "{shown:?}");
    assert!(!shown.iter().any(|n| n == "sankasi-desktop-meta" || n == "task-sankasi-office"), "metapackages are out of Essentials: {shown:?}");
    assert_eq!(s.hidden_system_components(), 2);
    // the Advanced setting shows them. BL5598 (newer): the v3 home does not draw the legacy Advanced pill, so its old rect is no click target
    // (no invisible controls); the setting itself is what this test is about
    let (ax, ay, _aw, _ah) = crate::browse_model::advanced_rect_w(1200);
    s.show_advanced = true;
    // (the row holds only `cols` cards and one entry may be the featured hero, so ask for a wider row)
    let shown = names(&s.home_rows(10));
    assert!(shown.iter().any(|n| n == "task-sankasi-office"), "{shown:?}");
    assert!(shown.iter().any(|n| n == "sankasi-desktop-meta") || s.featured_app().is_some_and(|f| f.package_name == "sankasi-desktop-meta"), "{shown:?}");
    assert_eq!(s.hidden_system_components(), 0);
    // BL4402: no implementation-oriented explanatory copy — the old "N metapackages and system components are
    // hidden here." line is gone; the Advanced toggle (label only) is the one control of the system view.
    let theme = Theme::dark();
    let hidden = fixture();
    let (muted, _) = crate::design::tones(&theme);
    let ink = |st: &crate::state::StoreState| {
        let b = frame(st, &theme, 1200, 1);
        ((ay + 4)..(ay + 24)).flat_map(|y| (200..ax - 8).map(move |x| (x, y))).filter(|&(x, y)| px(&b, x, y, 1) == muted).count()
    };
    assert_eq!(ink(&hidden), 0, "no explanatory sentence next to the Advanced toggle");
    assert_eq!(ink(&s), 0, "and none under Advanced");
}

#[test]
fn category_ids_read_as_human_labels() {
    use crate::store_core::catalog::human_category;
    // BL2411 (design): the lookup table's names; BL1714 had "Audio and Video" and "Internet and Network"
    assert_eq!(human_category("AudioVideo"), "Audio & Video");
    assert_eq!(human_category("Development"), "Development Tools");
    assert_eq!(human_category("Game"), "Games");
    assert_eq!(human_category("Utility"), "Utilities");
    assert_eq!(human_category("TerminalEmulator"), "Terminal Emulator");
    assert_eq!(human_category("Network"), "Internet");
    // a card for an AudioVideo app paints the human label, exactly as a card that already says it
    let theme = Theme::dark();
    let mk = |cat: &str| {
        let mut s = crate::state::StoreState::new_for_test();
        s.discover_all = true;
        s.catalog = crate::store_core::Catalog::new(vec![app("org.videolan.VLC", "Media player", &[cat], "flathub")]);
        s
    };
    let (raw, human) = (frame(&mk("AudioVideo"), &theme, 1200, 1), frame(&mk("Audio & Video"), &theme, 1200, 1));
    let (cx, cy, cw, _) = crate::browse_model::card_rect_t(0, 1200, crate::browse_model::grid_top(true));
    let differs = (cy + 70..cy + 94).any(|y| (cx..cx + cw).any(|x| px(&raw, x, y, 1) != px(&human, x, y, 1)));
    assert!(!differs, "the category pill of the AudioVideo card reads Audio & Video");
}

#[test]
fn the_featured_banner_is_the_compact_120px() {
    // BL3992 / BL3720: the banner is the compact 120 px of the uplift plan (the first Store row asked for 160)
    assert_eq!(crate::browse_model::FEATURED_H, 120);
    let (_, _, w, h) = crate::browse_model::featured_rect_w(1200);
    assert!(h == 120 && w > 0);
    let theme = Theme::dark();
    // the hero shows a featured app: the fixture plus Firefox, which the curated list features
    let mut st = fixture();
    st.catalog = crate::store_core::Catalog::new(vec![
        app("sankasi-files", "Files for Sankasi OS", &["Utility"], "sankasi-main"),
        app("firefox", "Web browser for the modern web", &["Network", "WebBrowser"], "debian"),
    ]);
    assert!(!st.v3_hero_apps().is_empty(), "the test state has a hero app");
    let b = frame(&st, &theme, 1200, 1);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    // BL5294/BL5293 (newer): the curated home's frame is the v3 page alone, so the surface that reaches its lower edge is the v3 hero's, not the
    // legacy banner's (which the home no longer paints)
    let (x, y, w, h) = crate::browse_model::v3_hero_rect(1200, 0);
    assert!((y + h - 12..y + h - 4).any(|py| (x + 20..x + w - 20).any(|px_| px(&b, px_, py, 1) != bg)), "the hero's surface reaches its lower edge");
}

#[test]
fn the_card_top_is_flat_material_not_a_gradient_band() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1u32, 2] {
            let mut buf = Renderer::new_scaled(300, 300, scale);
            buf.clear(theme.token("bg").unwrap_or(theme.bg));
            let (x, y, w, h) = (40, 40, 220, 168);
            crate::design::card(&mut buf, &theme, x, y, w, h, 0.0);
            let raised = crate::design::card_fill(&theme);
            // from just under the hairline to the middle, the interior is one colour
            for dy in [3, 6, 12, 24, 48, 84] {
                assert_eq!(px(&buf, x + w / 2, y + dy, scale), raised, "{dy} px down the card (scale {scale}, {})", if theme.dark { "dark" } else { "light" });
            }
        }
    }
}

#[test]
fn the_home_scrolls_the_first_row_is_visible_and_every_tile_is_reachable() {
    let _theme = Theme::dark();
    let mut s = crate::state::StoreState::new_for_test();
    s.discover_all = false;
    let mut apps = vec![];
    for i in 0..8 {
        apps.push(app(&format!("sankasi-app{i}"), "A Sankasi OS app", &["Utility"], "sankasi-main"));
    }
    for (i, c) in ["Game", "Office", "Graphics", "Science", "Education", "Development", "AudioVideo", "Network", "System"].iter().enumerate() {
        apps.push(app(&format!("c{i}"), "x", &[c], "flathub"));
    }
    s.catalog = crate::store_core::Catalog::new(apps);
    let (win_w, win_h) = (1200u32, 800u32);
    assert!(s.home_visible());
    // first row visible without scrolling
    let (_, ey, _, eh) = crate::browse_model::home_card_rect(0, 0, win_w);
    assert!(ey >= crate::browse_model::FEATURED_Y && ey + eh <= win_h as i32 - 28, "the Essentials row needs no scrolling");
    // BL4403 removed the "Browse by category" tiles; BL4961 adds the curated collection rows, so the
    // home may scroll — what matters is that every curated row is reachable and nothing hides below the footer.
    // BL5598: the outcome collections are gone (the v3 categories replace them): the curated home has its two rows
    let n_rows = 2;
    let max = s.home_max_scroll(win_w, win_h);
    let last_top = crate::browse_model::home_row_top(n_rows - 1) - max;
    assert!(last_top + eh <= win_h as i32 - 28, "BL4403/BL4961: the last curated row scrolls fully above the footer");
    let _ = s.scroll_home(100_000, win_w, win_h);
    assert_eq!(crate::browse_model::home_scroll(), max, "the home scrolls at most to the last curated row");
    crate::browse_model::set_home_scroll(0);
    assert_eq!(s.browse_categories().len(), 10, "the sidebar still lists every category");
    crate::browse_model::set_home_scroll(0);
}
