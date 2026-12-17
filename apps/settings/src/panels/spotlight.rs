//! BL9891 (owner/settings-mac-spotlight): the Spotlight page — Sankasi search settings,
//! mapped from the captured macOS page (/srv/sankasi/design-review/mac-settings-1215/mac/spotlight.png).
//!
//! The captured structure, retained card for card:
//! 1. the introductory icon/title/description card;
//! 2. the "Show Related Content" toggle card with its explanation and the search-privacy link;
//! 3. the card holding "Reset Quick Keys" (with the restore-defaults explanation and the
//!    "Reset Quick Keys…" button) over "Spotlight Search History" with its
//!    "Delete Search History…" button;
//! 4. the "Results from System" card — explanatory subtitle, then the Apps, Files (with its
//!    information button), Folders and Menu Items toggle rows;
//! 5. the "Help Apple Improve Search" card and the "Results from Clipboard" card are NOT
//!    carried over: Sankasi's search has no improvement-sharing service and no clipboard
//!    source, and a switch that gates nothing would be a dead control (the row makes the
//!    improvement-sharing card conditional on the same principle). Mobile-app integration
//!    (the capture's "iPhone Apps" row) is likewise absent — Sankasi has no mobile bridge.
//!
//! Every switch writes ~/.config/sankasi/search.json (search_prefs), which the launcher's
//! Spotlight-style search reads, so the page governs the shipped search, not a copy of it.
//! "Delete Search History…" clears the persisted recent searches (recent_searches);
//! "Reset Quick Keys…" restores the launcher chord's default binding (desktop.json).

use super::hits::{self, Act};
use super::{draw_button, draw_card, draw_text, draw_toggle, fit_row_text, text_lines_wrapped};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// The page's five switches, in capture order, with their row labels.
pub const TOGGLES: [(&'static str, &'static str); 5] = [
    ("show_related_content", "Show Related Content"),
    ("results_apps", "Apps"),
    ("results_files", "Files"),
    ("results_folders", "Folders"),
    ("results_menu_items", "Menu Items"),
];

const PAD: i32 = 16;
/// The intro card's icon tile (the macOS page's blue Spotlight mark).
const MARK_PX: u32 = 40;
const ROW_H: i32 = 44;

thread_local! {
    /// Whether the Files row's information note is expanded.
    static FILES_INFO_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Flip the Files row's information note (driven by the Files row's ⓘ button).
pub fn toggle_files_info() {
    FILES_INFO_OPEN.with(|c| c.set(!c.get()));
}

/// Collapse the Files information note (tests).
#[cfg(test)]
pub fn reset_for_test() {
    FILES_INFO_OPEN.with(|c| c.set(false));
    super::reset_animations();
}

/// Draw the Spotlight page.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32) {
    let prefs = crate::search_prefs::load();
    let muted = theme.token("text_secondary").unwrap_or(theme.mut_);
    let action = theme.token("text_action").unwrap_or(theme.accent);
    let inner_w = w.saturating_sub(2 * PAD as u32);
    let mut cy = y;

    // 1. The introductory card: mark, title, description.
    let desc = "Spotlight helps you quickly find things on your computer — apps, Settings \
        panels and files — and it searches your machine only: nothing you type leaves it.";
    let lines = text_lines_wrapped(font, desc, inner_w as i32 - MARK_PX as i32 - 12, 3);
    let intro_h = (lines.len() as i32).max(2) * 16 + 2 * PAD;
    super::draw_card(buf, theme, x, cy, w, intro_h as u32);
    let icon_colour = theme.token("accent").unwrap_or(theme.accent);
    let ix = x + PAD;
    let iy = cy + PAD;
    if !crate::tile_icons::draw(buf, "search", ix, iy) {
        if let Some(bmp) = sankasi_toolkit::icon_theme::render_scaled("search", MARK_PX, buf.scale(), icon_colour) {
            sankasi_toolkit::icons::blit_icon(buf, &bmp, ix, iy);
        }
    }
    let tx = ix + MARK_PX as i32 + 12;
    draw_text(buf, font, tx, cy + PAD - 2, "Spotlight", theme.token("fg_strong").unwrap_or(theme.fg));
    for (i, l) in lines.iter().enumerate() {
        draw_text(buf, font, tx, cy + PAD + 22 + i as i32 * 16, l, muted);
    }
    cy += intro_h + super::section_h();

    // 2. "Show Related Content" toggle card with explanation and the privacy link
    // (the capture shows no group headers above the first three cards — only the
    // "Results from System" card carries one).
    let rel_lines = text_lines_wrapped(
        font,
        "Allow related results — quick answers and Settings suggestions — to be shown when \
         searching. Sankasi searches locally: your queries are never sent to a partner or a server.",
        inner_w as i32,
        3,
    );
    let rel_h = ROW_H + rel_lines.len() as i32 * 16 + 20;
    draw_card(buf, theme, x, cy, w, rel_h as u32);
    toggle_row(buf, font, theme, x + PAD, cy, inner_w, "show_related_content", "Show Related Content", prefs.show_related_content);
    for (i, l) in rel_lines.iter().enumerate() {
        draw_text(buf, font, x + PAD, cy + ROW_H - 6 + i as i32 * 16, l, muted);
    }
    // the search-privacy link under the explanation
    let link_y = cy + rel_h as i32 - 20;
    let link_w = font.measure("About Search & Privacy…").ceil() as u32;
    draw_text(buf, font, x + PAD, link_y, "About Search & Privacy…", action);
    hits::add(x + PAD, link_y, link_w, 16, Act::SpotlightPrivacy);
    cy += rel_h + super::section_h();

    // 3. Quick keys over search history, one card with a divider (the capture's grouping).
    let qk_desc = "Restore Spotlight Quick Keys to their default settings.";
    let qk_lines = text_lines_wrapped(font, qk_desc, inner_w as i32 - 200, 2);
    let hist_h: i32 = 40;
    let qk_h = (qk_lines.len() as i32).max(1) * 16 + 24 + hist_h + 16;
    draw_card(buf, theme, x, cy, w, qk_h as u32);
    draw_text(buf, font, x + PAD, cy + 14, "Reset Quick Keys", theme.fg);
    for (i, l) in qk_lines.iter().enumerate() {
        draw_text(buf, font, x + PAD, cy + 36 + i as i32 * 16, l, muted);
    }
    let btn_label = "Reset Quick Keys…";
    let btn_w = (font.measure(btn_label).ceil() as u32 + 24).max(140);
    let btn_x = x + w as i32 - PAD - btn_w as i32;
    let btn_y = cy + 14;
    draw_button(buf, font, btn_x, btn_y, btn_w, btn_label, theme);
    hits::add(btn_x, btn_y, btn_w, 36, Act::SpotlightResetQuickKeys);
    // divider, then the history row
    let div_y = cy + qk_h - hist_h - 8;
    buf.fill_rect(x + PAD, div_y, w.saturating_sub(2 * PAD as u32), 1, theme.token("separator").unwrap_or(muted));
    draw_text(buf, font, x + PAD, div_y + 12, "Spotlight Search History", theme.fg);
    let hist_label = "Delete Search History…";
    let hist_w = (font.measure(hist_label).ceil() as u32 + 24).max(160);
    let hbtn_x = x + w as i32 - PAD - hist_w as i32;
    let hbtn_y = div_y + 4;
    draw_button(buf, font, hbtn_x, hbtn_y, hist_w, hist_label, theme);
    hits::add(hbtn_x, hbtn_y, hist_w, 36, Act::SpotlightDeleteHistory);
    cy += qk_h + super::section_h();

    // 4. "Results from System": subtitle then the toggle rows.
    super::draw_section_header(buf, font, x, cy, "Results from System", theme);
    cy += super::section_h();
    let sub = "Allows items and their content to appear in Spotlight.";
    let sub_h = 20;
    let info_open = FILES_INFO_OPEN.with(|c| c.get());
    let info_h = if info_open { 34 } else { 0 };
    let rows = 4;
    let card_h = sub_h + rows * ROW_H + info_h + PAD;
    draw_card(buf, theme, x, cy, w, card_h as u32);
    draw_text(buf, font, x + PAD, cy + 12, sub, muted);
    let mut ry = cy + sub_h;
    for (key, label) in &TOGGLES[1..] {
        toggle_row(buf, font, theme, x + PAD, ry, inner_w, key, label, pref_value(&prefs, key));
        if *key == "results_files" {
            // the information button the capture puts on the Files row
            let info_x = x + w as i32 - PAD - 60;
            draw_text(buf, font, info_x, ry + row_label_y(font), "ⓘ", action);
            hits::add(info_x - 4, ry, 28, ROW_H as u32, Act::SpotlightFilesInfo);
        }
        ry += ROW_H;
    }
    if info_open {
        let note = "Files come from your recently used documents and the local file index.";
        let shown = fit_row_text(font, note, inner_w);
        draw_text(buf, font, x + PAD, ry - ROW_H + ROW_H + 2, &shown, muted);
    }
    cy += card_h + super::section_h();
}

/// One switch row: the label left, the switch right, both registered for clicks.
fn toggle_row(
    buf: &mut Renderer,
    font: &mut FontCache,
    theme: &Theme,
    x: i32,
    y: i32,
    w: u32,
    key: &'static str,
    label: &str,
    on: bool,
) {
    draw_text(buf, font, x, row_label_y(font) + y - 8, label, theme.fg);
    let sw_x = x + w as i32 - 40;
    let sw_y = y + row_label_y(font);
    super::draw_toggle(buf, sw_x, sw_y, on, theme);
    hits::add(x, y, w, ROW_H as u32, Act::SpotlightToggle(key));
}

/// The label baseline inside a toggle row.
fn row_label_y(font: &FontCache) -> i32 {
    (ROW_H / 2 - font.ascent().round() as i32 / 2).max(8)
}

fn pref_value(prefs: &crate::search_prefs::SearchPrefs, key: &str) -> bool {
    match key {
        "results_apps" => prefs.results_apps,
        "results_files" => prefs.results_files,
        "results_folders" => prefs.results_folders,
        "results_menu_items" => prefs.results_menu_items,
        _ => prefs.show_related_content,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn render(w: u32) -> (Renderer, Theme, FontCache) {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(w + 2 * 272, 900);
        buf.clear(theme.bg);
        (buf, theme, font)
    }

    /// BL9891: the page draws every captured card and registers a hit for each control.
    #[test]
    fn bl9891_page_draws_all_cards_and_registers_every_control() {
        reset_for_test();
        hits::clear();
        let (mut buf, theme, mut font) = render(596);
        draw(&mut buf, &theme, &mut font, 272, 24, 596);
        let acts: Vec<Act> = hits::all().iter().map(|h| h.act.clone()).collect();
        for key in ["show_related_content", "results_apps", "results_files", "results_folders", "results_menu_items"] {
            assert!(
                acts.iter().any(|a| matches!(a, Act::SpotlightToggle(k) if *k == key)),
                "BL9891: the {key} switch must register a SpotlightToggle hit"
            );
        }
        assert!(acts.iter().any(|a| matches!(a, Act::SpotlightResetQuickKeys)), "BL9891: the Reset Quick Keys button must register");
        assert!(acts.iter().any(|a| matches!(a, Act::SpotlightDeleteHistory)), "BL9891: the Delete Search History button must register");
        assert!(acts.iter().any(|a| matches!(a, Act::SpotlightPrivacy)), "BL9891: the search-privacy link must register");
        // visible content
        let ink = buf.pixels().iter().filter(|&&p| p != 0).count();
        assert!(ink > 2000, "BL9891: the page must draw visible content ({ink} px)");
    }

    /// BL9891: flipping a switch through the real hit dispatch persists it for the launcher.
    #[test]
    fn bl9891_click_toggling_a_switch_persists_it() {
        reset_for_test();
        hits::clear();
        let before = crate::search_prefs::load();
        let (mut buf, theme, mut font) = render(596);
        draw(&mut buf, &theme, &mut font, 272, 24, 596);
        let hit = hits::all()
            .into_iter()
            .find(|h| matches!(h.act, Act::SpotlightToggle("results_apps")))
            .expect("the Apps row registers a hit");
        hits::click(hit.x + 2, hit.y + 2);
        let after = crate::search_prefs::load();
        assert_eq!(after.results_apps, !before.results_apps, "BL9891: clicking Apps must flip the persisted preference");
        assert_eq!(after.results_files, before.results_files, "BL9891: only the clicked switch changes");
        // click back so other tests in this process see defaults
        hits::clear();
        let (mut buf2, theme2, mut font2) = render(596);
        draw(&mut buf2, &theme2, &mut font2, 272, 24, 596);
        let hit = hits::all().into_iter().find(|h| matches!(h.act, Act::SpotlightToggle("results_apps"))).unwrap();
        hits::click(hit.x + 2, hit.y + 2);
        assert_eq!(crate::search_prefs::load().results_apps, before.results_apps);
    }

    /// BL9891: "Delete Search History…" clears the persisted history through the dispatch.
    #[test]
    fn bl9891_delete_history_clears_the_store() {
        crate::recent_searches::record("sankasi");
        crate::recent_searches::record("wallpaper");
        assert!(!crate::recent_searches::load().is_empty());
        let r = hits::perform(&Act::SpotlightDeleteHistory).expect("delete history");
        assert!(crate::recent_searches::load().is_empty(), "BL9891: the history must be gone: {r}");
    }

    /// BL9891: "Reset Quick Keys…" restores the live app-launch chords to their defaults.
    #[test]
    fn bl9891_reset_quick_keys_restores_the_default_chords() {
        let defaults = crate::desktop_config::default_shortcuts();
        let def = defaults.iter().find(|s| s.action == "files").expect("Files has a default chord");
        // disturb the Files chord, then reset through the dispatch
        let rebind = crate::desktop_config::rebind_shortcut("files", def.key, !def.ctrl, def.shift, def.super_key, def.alt);
        assert!(rebind.is_ok(), "the test needs to disturb a live chord: {rebind:?}");
        let r = hits::perform(&Act::SpotlightResetQuickKeys);
        assert!(r.is_ok(), "BL9891: reset must succeed: {r:?}");
        let now = crate::desktop_config::load();
        let cur = now.shortcuts.iter().find(|s| s.action == "files").expect("Files keeps its binding");
        assert_eq!(
            (cur.key, cur.ctrl, cur.shift, cur.super_key, cur.alt),
            (def.key, def.ctrl, def.shift, def.super_key, def.alt),
            "BL9891: the Files chord must be back to its default: {r:?}"
        );
        let msg = r.unwrap();
        let n: usize = msg.split(' ').next().unwrap_or("0").parse().unwrap_or(0);
        assert!(n >= 1, "BL9891: the reset must report what it restored: {msg}");
    }

    /// BL9891: the Files information button expands its note through the dispatch.
    #[test]
    fn bl9891_files_info_button_toggles_the_note() {
        reset_for_test();
        hits::clear();
        let (mut buf, theme, mut font) = render(596);
        draw(&mut buf, &theme, &mut font, 272, 24, 596);
        let hit = hits::all().into_iter().find(|h| matches!(h.act, Act::SpotlightFilesInfo)).expect("the Files row registers its information button");
        hits::click(hit.x + 2, hit.y + 2);
        assert!(FILES_INFO_OPEN.with(|c| c.get()), "BL9891: the info button must expand the note");
        // the note text is drawn on the next frame
        let (mut buf2, theme2, mut font2) = render(596);
        draw(&mut buf2, &theme2, &mut font2, 272, 24, 596);
        reset_for_test();
    }
}