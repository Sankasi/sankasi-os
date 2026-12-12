//! BL2632 on rendered frames (docs/design/files-ql-trash-props-archive.md section 2): the Trash table and the Files Preferences sheet.
use crate::batch2_harness::{Win, H, W};
use crate::controls::{self, Act};
use crate::details::{Column, DetailsState};
use crate::trash_service::Retention;
use crate::trash_view::*;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::{Duration, SystemTime};

fn px(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = buf.pixels()[(y as u32 * buf.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn trash_with(items: &[(&str, &str, u64, usize)]) -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let base = d.path().join("Trash");
    std::fs::create_dir_all(base.join("files")).unwrap();
    std::fs::create_dir_all(base.join("info")).unwrap();
    for (name, original, age_secs, bytes) in items {
        std::fs::write(base.join("files").join(name), vec![b'x'; *bytes]).unwrap();
        let when = SystemTime::now() - Duration::from_secs(*age_secs);
        std::fs::write(base.join("info").join(format!("{name}.trashinfo")), format!("[Trash Info]\nPath={original}\nDeletionDate={}\n", crate::trash_service::format_deletion_date(when))).unwrap();
    }
    crate::model::set_test_trash_base(base.clone());
    (d, base)
}

const ITEMS: [(&str, &str, u64, usize); 3] = [
    ("old.txt", "/home/robin/Projects/Atlas/old.txt", 20 * 86_400, 3000),
    ("mid.txt", "/home/robin/Documents/mid.txt", 3 * 3600, 20),
    ("new.txt", "/home/robin/Desktop/new.txt", 120, 1_500_000),
];

#[test]
fn bl2632_deleted_reads_relative_for_a_week_then_the_date() {
    let now = SystemTime::now();
    let ago = |s: u64| Some(now - Duration::from_secs(s));
    assert_eq!(deleted_text(now, ago(5)), "Just now");
    assert_eq!(deleted_text(now, ago(120)), "2 minutes ago");
    assert_eq!(deleted_text(now, ago(60)), "1 minute ago");
    assert_eq!(deleted_text(now, ago(2 * 3600 + 5)), "2 hours ago");
    assert_eq!(deleted_text(now, ago(3 * 86_400)), "3 days ago");
    let old = deleted_text(now, ago(8 * 86_400));
    assert!(old.len() == 10 && old.as_bytes()[4] == b'-', "more than 7 days shows the date: {old}");
    assert_eq!(deleted_text(now, None), "");
}

#[test]
fn bl2632_original_location_is_cut_at_its_start_keeping_the_end_of_the_path() {
    let m = |s: &str| s.chars().count() as i32 * 7;
    assert_eq!(start_ellipsis("/home/robin/Projects/Atlas", 400, &m), "/home/robin/Projects/Atlas");
    assert_eq!(start_ellipsis("/home/robin/Projects/Atlas", 17 * 7, &m), "/\u{2026}/Projects/Atlas");
    assert_eq!(start_ellipsis("/home/robin/Projects/Atlas", 8 * 7, &m), "/\u{2026}/Atlas");
    let tiny = start_ellipsis("/a/VeryLongFolderName", 7 * 7, &m);
    assert!(tiny.starts_with('\u{2026}') && m(&tiny) <= 7 * 7 && tiny.ends_with("Name"), "{tiny}");
}

#[test]
fn bl2632_the_columns_are_fixed_where_the_spec_says() {
    for w in [700, 1000, 1200] {
        let c = columns(w);
        let (_, _, dw) = c[2];
        let (_, sx, sw) = c[3];
        let (_, _, ow) = c[1];
        assert_eq!((dw, sw), (140, 80), "Deleted 140 px, Size 80 px");
        assert!(ow >= 200, "Original location is flexible with a minimum of 200 px: {ow}");
        assert_eq!(sx + sw, w - 16, "Size ends at the right padding");
    }
    assert_eq!((HEADER_H, ROW_H, MARKER_W, TOOLTIP_DELAY_MS), (28, 28, 3, 400));
}

fn table(st: &DetailsState, entries: &[crate::model::Entry], sel: Option<usize>, hov: Option<usize>, theme: &Theme) -> Renderer {
    controls::clear();
    let mut f = Renderer::new_scaled_f(W, 400, 1.0);
    f.clear(theme.bg);
    draw(st, entries, sel, hov, &mut f, theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, W as i32, 400);
    f
}

#[test]
fn bl2632_trash_rows_are_28px_with_hover_fill_and_a_3px_accent_marker_on_the_selected_one() {
    let (_d, base) = trash_with(&ITEMS);
    let mut m = crate::model::FileModel::new();
    m.navigate_to(base.join("files").to_str().unwrap());
    assert!(m.in_trash());
    let mut st = DetailsState::default();
    st.sync_trash(true, m.entries().len());
    assert!(st.in_trash_mode());
    assert_eq!((st.sort, st.ascending), (Column::Deleted, false), "the Trash opens newest first");
    for theme in [Theme::dark(), Theme::light()] {
        let e = m.entries();
        let order = st.order(e, &|_| vec![]);
        let names: Vec<&str> = order.iter().map(|&i| e[i].name.as_str()).collect();
        assert_eq!(names, ["new.txt", "mid.txt", "old.txt"]);
        let (sel, hov) = (order[0], order[2]);
        let f = table(&st, e, Some(sel), Some(hov), &theme);
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let selected = theme.token("selected").unwrap_or(theme.panel);
        let hover = theme.token("hover").unwrap_or([37, 42, 50]);
        let row = |r: i32| HEADER_H + r * ROW_H + 2;
        for dx in 0..3 {
            assert_eq!(px(&f, dx, row(0)), accent, "3 px accent marker, column {dx}");
        }
        assert_ne!(px(&f, 3, row(0)), accent, "the marker is exactly 3 px wide");
        assert_eq!(px(&f, 300, row(0)), selected, "the selected row has the selected fill, full width");
        assert_eq!(px(&f, 5, row(2)), hover, "the hovered row has the hover fill");
        assert_eq!(px(&f, 5, row(1)), theme.bg, "the others stay plain");
        assert_eq!(px(&f, 300, HEADER_H + 3 * ROW_H + 2), theme.bg, "rows are 28 px: no fourth row");
    }
}

#[test]
fn bl2632_sizes_are_right_aligned_and_headings_are_28px_sortable_overlines() {
    let (_d, base) = trash_with(&ITEMS);
    let mut w = Win::new(&base.join("files"));
    w.draw();
    assert_eq!(w.content.mode, crate::view::ViewMode::Details, "the list becomes the Trash table");
    let hits = controls::all();
    for c in [Column::Original, Column::Deleted, Column::Size, Column::Name] {
        let h = hits.iter().find(|h| h.act == Act::DetailSort(c)).unwrap_or_else(|| panic!("{c:?} heading is a control"));
        assert_eq!(h.visual.h as i32, 28, "{c:?}: the heading is 28 px");
    }
    let size = hits.iter().find(|h| h.act == Act::DetailSort(Column::Size)).unwrap();
    assert_eq!(size.visual.w as i32, 80);
    // right aligned: the right edge of the text is the same for the 20 byte and the 1.5 MB row
    let st = &w.content.details;
    let e = w.model.entries();
    let order = st.order(e, &|_| vec![]);
    let theme = Theme::dark();
    let f = table(st, e, None, None, &theme);
    let edge = |r: usize| -> i32 {
        let y0 = HEADER_H + r as i32 * ROW_H;
        (columns(W as i32)[3].1..W as i32).rev().find(|&x| (y0 + 4..y0 + 24).any(|y| px(&f, x, y) != theme.bg)).unwrap_or(-1)
    };
    assert!((edge(0) - edge(1)).abs() <= 2 && edge(0) > columns(W as i32)[3].1 + 40, "sizes end at the same x: {} vs {}", edge(0), edge(1));
    assert_eq!(e[order[0]].name, "new.txt");
    // a click on Size sorts by size, ascending; a second click reverses
    assert!(w.click(&Act::DetailSort(Column::Size)));
    let names = |w: &Win| w.content.details.last_order().into_iter().map(|i| w.model.entries()[i].name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&w), ["mid.txt", "old.txt", "new.txt"]);
    assert!(w.click(&Act::DetailSort(Column::Size)));
    assert_eq!(names(&w), ["new.txt", "old.txt", "mid.txt"]);
    assert!(w.click(&Act::DetailSort(Column::Original)));
    assert_eq!(names(&w), ["new.txt", "mid.txt", "old.txt"], "Original location sorts by the folder: Desktop, Documents, Projects");
}

#[test]
fn bl2632_the_original_path_shows_in_a_tooltip_over_the_original_location_cell() {
    let (_d, base) = trash_with(&ITEMS);
    let mut w = Win::new(&base.join("files"));
    w.draw();
    let e = w.model.entries().to_vec();
    let st = &w.content.details;
    let order = st.order(&e, &|_| vec![]);
    let (_, ox, ow) = columns(W as i32)[1];
    let y = HEADER_H + ROW_H / 2; // the first row: the newest
    assert_eq!(tooltip_at(st, &e, W as i32, ox + ow / 2, y).as_deref(), Some("/home/robin/Desktop/new.txt"), "the full original path");
    let _ = order;
    assert_eq!(tooltip_at(st, &e, W as i32, ox - 20, y), None, "only the Original location cell has it");
    assert_eq!(tooltip_at(st, &e, W as i32, ox + 5, 3), None, "not on the heading");
    // drawn: a popover with the path in it
    let theme = Theme::dark();
    let mut f = Renderer::new(W, 200);
    f.clear(theme.bg);
    draw_tooltip(&mut f, &theme, &mut FontCache::new(13.0), "/home/robin/Desktop/new.txt", (100, 60));
    assert_ne!(px(&f, 120, 80), theme.bg, "the tooltip is painted below the pointer");
}

#[test]
fn bl2632_leaving_the_trash_returns_to_the_list_and_the_normal_columns() {
    let (_d, base) = trash_with(&ITEMS);
    let mut w = Win::new(&base.join("files"));
    assert_eq!(w.content.mode, crate::view::ViewMode::Details);
    let other = tempfile::tempdir().unwrap();
    w.model.navigate_to(other.path().to_str().unwrap());
    w.draw();
    assert_eq!(w.content.mode, crate::view::ViewMode::List, "the view that was replaced comes back");
    assert!(!w.content.details.in_trash_mode());
    assert_eq!(w.content.details.sort, Column::Name, "the Trash sort does not follow into other folders");
}

// ---- the Preferences sheet --------------------------------------------------------------------------------------------------------

fn prefs_win() -> (tempfile::TempDir, Win) {
    let d = tempfile::tempdir().unwrap();
    let mut w = Win::new(d.path());
    w.key(51, false, true, false); // Ctrl+,
    (d, w)
}

fn rect_of(act: &Act) -> (i32, i32, i32, i32) {
    let h = controls::all().into_iter().rev().find(|h| &h.act == act).unwrap_or_else(|| panic!("{act:?} is not on screen"));
    (h.visual.x as i32, h.visual.y as i32, h.visual.w as i32, h.visual.h as i32)
}

#[test]
fn bl2632_ctrl_comma_opens_the_sheet_480_by_400_and_close_or_escape_closes_it() {
    let (_d, mut w) = prefs_win();
    assert!(w.model.preferences.is_some(), "Ctrl+, opens Files Preferences");
    w.draw();
    let (sx, sy, sw, sh) = rect_of(&Act::PrefsInside);
    assert_eq!((sw, sh), (480, 400), "the sheet is 480 x 400");
    assert_eq!((sx, sy), ((W as i32 - 480) / 2, (H as i32 - 400) / 2), "centred");
    let (_, _, dw, dh) = rect_of(&Act::PrefsRetentionToggle);
    assert_eq!((dw, dh), (200, 28), "the dropdown is 200 x 28");
    let (_, _, cw, ch) = rect_of(&Act::PrefsClose);
    assert_eq!(ch, 28, "Close is 28 px high");
    assert!(cw >= 56);
    // opaque surface and the rounded xl corner
    let theme = Theme::dark();
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let mut buf = Renderer::new(W, H);
    buf.clear(theme.bg);
    let s = crate::preferences::Sheet::open();
    crate::preferences::draw(&mut buf, &theme, &mut FontCache::new(13.0), &s, Some(0), false, W, H, (0, 0));
    assert_eq!(px(&buf, sx + 240, sy + 6), surface, "the sheet is opaque");
    assert_ne!(px(&buf, sx + 1, sy + 1), surface, "the corner is rounded (radius xl)");
    w.key(1, false, false, false);
    assert!(w.model.preferences.is_none(), "Escape closes it");
    w.key(51, false, true, false);
    assert!(w.click(&Act::PrefsClose));
    assert!(w.model.preferences.is_none(), "Close closes it");
}

#[test]
fn bl2632_the_auto_empty_dropdown_offers_four_choices_keeps_the_pick_and_shows_it_again() {
    let (_d, mut w) = prefs_win();
    w.draw();
    assert_eq!(crate::preferences::retention_label(w.model.preferences.as_ref().unwrap().retention), "Never", "the rule in effect is shown (Never until one is chosen)");
    assert!(w.click(&Act::PrefsRetentionToggle));
    let labels: Vec<_> = (0..4).map(|i| rect_of(&Act::PrefsRetention(i))).collect();
    assert!(labels.windows(2).all(|p| p[1].1 - p[0].1 == 28), "four 28 px options");
    assert!(w.click(&Act::PrefsRetention(3)));
    assert_eq!(crate::trash_service::load(), Retention::OnLogout, "On logout is kept: the logout service reads it");
    assert!(!w.model.preferences.as_ref().unwrap().dropdown_open);
    for (i, want) in [(0, Retention::Never), (1, Retention::Days(7)), (2, Retention::Days(30))] {
        assert!(w.click(&Act::PrefsRetentionToggle));
        assert!(w.click(&Act::PrefsRetention(i)));
        assert_eq!(crate::trash_service::load(), want);
    }
    // the keyboard: open with the mouse, Down twice, Enter
    assert!(w.click(&Act::PrefsRetentionToggle));
    w.key(1, false, false, false);
    assert!(w.model.preferences.is_some() && !w.model.preferences.as_ref().unwrap().dropdown_open, "Escape closes the dropdown first");
    assert!(w.click(&Act::PrefsRetentionToggle));
    w.key(108, false, false, false);
    w.key(28, false, false, false);
    assert_eq!(crate::trash_service::load(), Retention::OnLogout, "Down then Enter picks the next choice (After 30 days -> On logout)");
}

#[test]
fn bl2632_views_thumbnails_and_privacy_controls_do_what_they_say() {
    let (_d, mut w) = prefs_win();
    w.draw();
    assert!(w.click(&Act::PrefsViewMode(2)));
    assert_eq!(w.content.mode, crate::view::ViewMode::Details, "the Details radio changes the view");
    assert!(w.click(&Act::PrefsViewMode(1)));
    assert_eq!(w.content.mode, crate::view::ViewMode::Grid);
    let before = w.model.showing_hidden();
    assert!(w.click(&Act::PrefsShowHidden));
    assert_eq!(w.model.showing_hidden(), !before, "the switch shows hidden files");
    assert!(w.click(&Act::PrefsThumb(2)));
    assert_eq!(crate::files_prefs::load().thumb, crate::files_prefs::ThumbSize::Large, "the size is kept");
    assert!(w.click(&Act::PrefsThumb(0)));
    assert_eq!(crate::files_prefs::load().thumb, crate::files_prefs::ThumbSize::Small);
    assert!(crate::files_prefs::load().remote_thumbs);
    assert!(w.click(&Act::PrefsRemoteThumbs));
    assert!(!crate::files_prefs::load().remote_thumbs, "the remote files switch is kept");
    crate::search_history::record("budget 2026");
    assert_eq!(crate::search_history::load(), ["budget 2026"]);
    assert!(w.click(&Act::PrefsClearHistory));
    assert!(crate::search_history::load().is_empty(), "Clear search history clears it");
    assert!(w.model.preferences.as_ref().unwrap().cleared);
    assert_eq!(crate::preferences::settings_args(), ["--open", "sankasi-settings://privacy-security"]);
    assert!(w.registered(&Act::PrefsOpenSearchSettings), "the indexing link is a control");
}

#[test]
fn bl2632_search_history_keeps_the_last_fifty_and_typing_on_replaces_the_line_before() {
    let _t = tempfile::tempdir().unwrap();
    crate::search_history::record("a");
    assert!(crate::search_history::load().is_empty(), "one letter is not a search");
    for q in ["bu", "bud", "budget", "report"] {
        crate::search_history::record(q);
    }
    assert_eq!(crate::search_history::load(), ["budget", "report"]);
    for i in 0..60 {
        crate::search_history::record(&format!("query {i}"));
    }
    let h = crate::search_history::load();
    assert_eq!(h.len(), 50);
    assert_eq!(h.last().unwrap(), "query 59");
}

#[test]
fn bl2632_ctrl_comma_is_bound_and_does_not_collide() {
    let t = crate::shortcuts::table();
    let c = t.chord_of(crate::shortcuts::Command::Preferences).expect("a chord");
    assert_eq!(c.text(), "Ctrl+,");
    assert_eq!(crate::shortcuts::Chord::parse("Ctrl+,"), Some(c));
    let all: Vec<_> = crate::shortcuts::Command::ALL.iter().filter_map(|k| t.chord_of(*k)).collect();
    assert_eq!(all.iter().filter(|x| **x == c).count(), 1, "no other command has Ctrl+,");
    assert!(crate::batch4::app_menu().iter().flat_map(|g| g.items.iter()).any(|i| i.command == crate::commands::Id::Preferences && i.shortcut.as_deref() == Some("Ctrl+,")), "the app menu lists Preferences with its shortcut");
}

#[test]
fn bl2632_thumbnail_sizes_give_the_grid_small_medium_and_large_tiles() {
    use crate::view::*;
    // BL5285: the default grid icon is 64 px, i.e. the Large tile
    assert!(large_tiles(), "Large is the default (BL5285)");
    assert_eq!((grid_card_w(), grid_card_h(), grid_icon()), (200, 138, 64));
    let (_d, mut w) = prefs_win();
    w.draw();
    assert!(w.click(&Act::PrefsThumb(1)));
    let medium = (grid_card_w(), grid_card_h(), grid_icon());
    assert_eq!(medium, (160, 110, 48));
    assert!(w.click(&Act::PrefsThumb(2)));
    assert!(large_tiles(), "the Large stop switches the grid to the large tile");
    assert_eq!((grid_card_w(), grid_card_h(), grid_icon()), (200, 138, 64), "design: Large 200 x 138, icon 64");
    assert!((1000 - 20) / (grid_card_w() + 20) < (1000 - 20) / (160 + 20), "fewer, bigger tiles");
    assert!(w.click(&Act::PrefsThumb(0)));
    assert_eq!((grid_card_w(), grid_card_h(), grid_icon()), (120, 84, 36), "design: Small 120 x 84, icon 36");
    assert!(w.click(&Act::PrefsThumb(1)));
    assert!(!large_tiles(), "Medium returns to the normal tile");
    assert_eq!((grid_card_w(), grid_card_h(), grid_icon()), medium);
    assert!(w.click(&Act::PrefsThumb(2)), "leave the default (Large) the way the test found it");
}
