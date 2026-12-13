//! BL2411 (design review 12-store: "AudioVideo" was exposed): Store category labels are the lookup table's human names, never the raw
//! freedesktop ids. Painted through the production card path.
use super::*;
use crate::store_core::catalog::human_category;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn card_app(cat: &str) -> crate::store_core::AppInfo {
    serde_json::from_value(serde_json::json!({
        "id": "org.example.App", "name": "Example", "summary": "An app", "pkgname": "org.example.App",
        "origin": "flathub", "categories": {"category": [cat]},
    }))
    .unwrap()
}

fn card_frame(cat: &str, theme: &Theme) -> (Renderer, (i32, i32, i32, i32)) {
    let mut s = crate::state::StoreState::new_for_test();
    s.discover_all = true;
    s.catalog = crate::store_core::Catalog::new(vec![card_app(cat)]);
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled(1200, 800, 1);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    draw(std::time::Instant::now(), &mut buf, theme, &mut font, 0, 0, 1200, 772, &s);
    let r = crate::browse_model::card_rect_t(0, 1200, crate::browse_model::grid_top(true));
    (buf, (r.0, r.1, r.2 as i32, r.3 as i32))
}

#[test]
fn bl2411_the_lookup_table_names_the_freedesktop_categories() {
    for (raw, want) in [
        ("AudioVideo", "Audio & Video"), ("Development", "Development Tools"), ("Network", "Internet"), ("Utility", "Utilities"),
        ("Game", "Games"), ("System", "System"), ("WebBrowser", "Web Browser"), ("TerminalEmulator", "Terminal Emulator"),
        ("Graphics", "Graphics"), ("Office", "Office"), ("Education", "Education"), ("Science", "Science"),
    ] {
        assert_eq!(human_category(raw), want, "{raw}");
    }
    // no run-together id gets through: whatever the id, a label with capitals inside a word is split
    for raw in ["AudioVideo", "WebBrowser", "TerminalEmulator", "RasterGraphics", "ProjectManagement"] {
        assert!(human_category(raw).contains(' '), "{raw} -> {}", human_category(raw));
    }
}

#[test]
fn bl2411_a_card_paints_the_human_category_not_the_raw_id() {
    for theme in [Theme::dark(), Theme::light()] {
        for raw in ["AudioVideo", "Development", "Network", "Utility", "System", "TerminalEmulator"] {
            let human = human_category(raw);
            let (a, (cx, cy, cw, ch)) = card_frame(raw, &theme);
            let (b, _) = card_frame(&human, &theme);
            let px = |buf: &Renderer, x: i32, y: i32| buf.pixels()[(y as u32 * 1200 + x as u32) as usize];
            let differs = (cy..cy + ch).any(|y| (cx..cx + cw).any(|x| px(&a, x, y) != px(&b, x, y)));
            assert!(!differs, "dark={}: the {raw} card reads {human}", theme.dark);
        }
        // and the raw id really is a different picture from the human label's (the label is painted, not left blank)
        let (raw_painted, (cx, cy, cw, ch)) = card_frame("Development", &theme);
        let (other, _) = card_frame("Office", &theme);
        let px = |buf: &Renderer, x: i32, y: i32| buf.pixels()[(y as u32 * 1200 + x as u32) as usize];
        assert!((cy..cy + ch).any(|y| (cx..cx + cw).any(|x| px(&raw_painted, x, y) != px(&other, x, y))), "the category text is painted");
    }
}

/// The sidebar, the category cards and the browse cards show one name per category: the label of a canonical display category is
/// what `human_category` says of its raw ids, and every drawing site goes through `category_label` (the canonical name stays the key).
#[test]
fn bl2411_the_sidebar_and_the_cards_use_the_same_visible_names() {
    use crate::store_core::catalog::{category_label, map_to_freedesktop_category};
    for raw in ["AudioVideo", "Development", "Education", "Game", "Graphics", "Network", "Office", "Science", "System", "Utility"] {
        let canonical = map_to_freedesktop_category(raw).unwrap_or_else(|| panic!("{raw} has a display category"));
        assert_eq!(category_label(canonical), human_category(raw), "{raw}: sidebar/card label vs browse-card label");
    }
    assert_eq!(category_label("Development"), "Development Tools");
    // the Categories page's own table (human_category_name, landed with the same BL) says the same of every canonical category
    for canonical in ["Audio & Video", "Development", "Education", "Games", "Graphics", "Internet", "Office", "Science", "System", "Utilities"] {
        assert_eq!(category_label(canonical), crate::ui_categories::human_category_name(canonical), "{canonical}");
    }
    // the canonical names are still the filter keys: nothing in the label function changes what a click selects
    assert_eq!(map_to_freedesktop_category("IDE"), Some("Development"));
    // every place that paints a category name goes through the label
    for (file, src, needles) in [
        ("ui_categories.rs", include_str!("ui_categories.rs"), 2usize),
        ("ui_browse.rs", include_str!("ui_browse.rs"), 1), // BL5294 (newer): the sidebar category list is gone; the card label remains
        ("ui_app_page.rs", include_str!("ui_app_page.rs"), 0), // BL5283 (newer): the Information card does not paint the category name
    ] {
        let n = src.matches("category_label").count() + src.matches("human_category_name(").count().saturating_sub(1); // (the Categories page uses its own table, checked equal above; one match is its definition)
        assert!(n >= needles, "{file}: {n} uses of category_label, expected at least {needles}");
    }
}
