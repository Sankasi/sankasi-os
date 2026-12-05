//! BL3491 Open Recent, BL3492 split view, BL3493 word wrap: behaviour through `App`, the same calls the menu and the pointer make.

use super::*;
use crate::app_menu::{self, Cmd};
use sankasi_toolkit::text::FontCache;

fn tmp(name: &str, body: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("sk-text-bl3491-{}-{}", std::process::id(), name));
    std::fs::write(&d, body).unwrap();
    d
}

fn app_with(text: &str) -> App {
    let mut d = Document::new();
    d.set_content(text);
    App::new(d)
}

#[test]
fn opening_a_file_makes_it_the_newest_recent_and_the_menu_reopens_it() {
    let (a, b) = (tmp("a.txt", "alpha"), tmp("b.txt", "beta"));
    let mut app = app_with("");
    app.persist = true;
    app.after_open(&a);
    app.after_open(&b);
    let shown = app.recent.shown();
    assert_eq!(shown[0], b, "newest first");
    let m = app_menu::model(&app.recent, false, false, true);
    let g = m.groups.iter().find(|g| g.title == "Open Recent").unwrap();
    assert_eq!(g.items.len(), 2);
    assert_eq!(app.menu_command(&Cmd::OpenRecent(0)), Action::None);
    assert_eq!(app.editor.doc.content, "beta");
    assert!(app.menu_command(&Cmd::OpenRecent(1)) == Action::None);
    assert_eq!(app.editor.doc.content, "alpha");
    let _ = (std::fs::remove_file(a), std::fs::remove_file(b));
}

#[test]
fn recent_is_empty_in_tests_and_a_missing_file_is_not_opened() {
    let mut app = app_with("keep");
    assert!(app.recent.is_empty());
    assert!(!app.open_recent(0));
    assert_eq!(app.editor.doc.content, "keep");
}

#[test]
fn split_right_opens_at_half_in_220_ms_and_unsplit_closes_it() {
    let mut app = app_with("one\ntwo");
    app.view_w = 800;
    assert!(app.divider_x().is_none());
    app.split_right();
    assert!(app.split_animating());
    app.split.as_mut().unwrap().anim.as_mut().unwrap().start -= std::time::Duration::from_millis(SPLIT_ANIM_MS as u64 + 1);
    app.tick_split();
    assert!(!app.split_animating());
    assert_eq!(app.divider_x(), Some(400));
    app.unsplit();
    app.split.as_mut().unwrap().anim.as_mut().unwrap().start -= std::time::Duration::from_millis(SPLIT_ANIM_MS as u64 + 1);
    app.tick_split();
    assert!(app.split.is_none(), "one pane again");
}

#[test]
fn the_two_panes_keep_their_own_caret_and_scroll_over_one_text() {
    let mut app = app_with("a\nb\nc\nd\ne");
    app.view_w = 800;
    app.split_right();
    app.split.as_mut().unwrap().anim = None;
    app.editor.set_caret(0, false);
    app.focus_pane(true);
    app.editor.set_caret(6, false);
    app.scroll(2);
    app.focus_pane(false);
    assert_eq!(app.editor.caret(), 0, "the left pane kept its caret");
    assert_eq!(app.scroll_line, 0, "and its scroll");
    app.focus_pane(true);
    assert_eq!(app.editor.caret(), 6);
    assert_eq!(app.scroll_line, 2);
    app.text("X");
    app.focus_pane(false);
    assert!(app.editor.doc.content.contains('X'), "both panes show the one document");
}

#[test]
fn the_divider_drags_between_20_and_80_percent() {
    let font = FontCache::new(13.0);
    let mut app = app_with("text");
    app.view_w = 1000;
    app.split_right();
    app.split.as_mut().unwrap().anim = None;
    assert_eq!(app.divider_x(), Some(500));
    app.pointer_down(500, 100, &font, false);
    app.pointer_move(50, 100, &font);
    assert_eq!(app.divider_x(), Some(200), "clamped at 20 percent");
    app.pointer_move(990, 100, &font);
    assert_eq!(app.divider_x(), Some(800), "clamped at 80 percent");
    app.pointer_move(300, 100, &font);
    assert_eq!(app.divider_x(), Some(300), "follows the pointer directly");
    app.pointer_up();
    assert!(!app.split.as_ref().unwrap().dragging);
}

#[test]
fn a_click_in_the_other_pane_gives_it_the_keyboard() {
    let font = FontCache::new(13.0);
    let mut app = app_with("text");
    app.view_w = 1000;
    app.split_right();
    app.split.as_mut().unwrap().anim = None;
    assert!(!app.split.as_ref().unwrap().focus_right);
    app.pointer_down(700, 12, &font, false);
    app.pointer_up();
    assert!(app.split.as_ref().unwrap().focus_right);
}

#[test]
fn switching_tabs_ends_the_split() {
    let mut app = app_with("x");
    app.split_right();
    app.open_tab(Document::new());
    app.split_right();
    app.switch_tab(0);
    assert!(app.split.is_none());
}

#[test]
fn word_wrap_toggles_and_is_remembered_per_file() {
    let f = tmp("w.txt", "w");
    let mut app = app_with("w");
    app.persist = true;
    app.editor.doc.path = Some(f.clone());
    assert!(!app.editor.wrap);
    app.menu_command(&Cmd::WordWrap);
    assert!(app.editor.wrap);
    assert!(app.session.wrap_for(&f));
    app.after_open(&f);
    assert!(app.editor.wrap, "reopened with wrap as left");
    app.menu_command(&Cmd::WordWrap);
    assert!(!app.session.wrap_for(&f));
    let _ = std::fs::remove_file(f);
}

#[test]
fn wrapped_text_breaks_at_the_pane_width_and_unwrapped_does_not() {
    let font = FontCache::new(13.0);
    let long = "word ".repeat(80);
    let mut app = app_with(&long);
    app.view_w = 400;
    let w = app.wrap_width(400);
    assert!(w.is_none(), "off: no wrap column");
    app.editor.wrap = true;
    let w = app.wrap_width(400).unwrap();
    assert!(w <= (400 - app.gutter_w()) as f32, "wrap column is the width minus the gutter");
    let rows = wrap::rows_from(&app.editor.doc.content, 0, 50, Some(w), &|t| font.measure(t));
    assert!(rows.len() > 3, "one long line shows as several rows");
}

#[test]
fn wrapping_ten_megabytes_of_visible_rows_costs_only_the_rows_shown() {
    let font = FontCache::new(13.0);
    let text = "lorem ipsum dolor sit amet ".repeat(10_000_000 / 27);
    let t = std::time::Instant::now();
    let rows = wrap::rows_from(&text, 0, 60, Some(600.0), &|s| font.measure(s));
    assert!(rows.len() >= 50);
    assert!(t.elapsed().as_millis() < 100, "{} ms", t.elapsed().as_millis());
}

/// BL3410: the shortcuts the Text Editor's .desktop entry gives the overlay are rows of its own table.
#[test]
fn bl3410_the_overlay_shortcuts_in_the_desktop_entry_are_in_the_shortcut_table() {
    let desktop = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/sankasi-text.desktop")).unwrap();
    let line = desktop.lines().find_map(|l| l.strip_prefix("X-Sankasi-Shortcuts=")).expect("the entry lists its shortcuts");
    let listed: Vec<(&str, &str)> = line.split(';').filter_map(|e| e.split_once('=')).collect();
    assert_eq!(listed.len(), 6, "six, the most the overlay shows");
    for (chord, label) in &listed {
        assert!(SHORTCUT_TABLE.iter().any(|(_, _, _, d)| d.starts_with(chord)), "{chord} ({label}) is a shortcut of the table");
    }
}

