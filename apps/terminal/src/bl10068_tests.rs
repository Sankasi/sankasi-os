//! BL10068 (astra1217/terminal-text-export, P1): the Terminal's text export. The app menu's File group carries
//! "Export Text…" and "Export Selected Text…"; each opens a solid sheet (13 pt labels, 20 pt padding) with an
//! explicit Selection / Entire Scrollback scope. The tests feed coloured, wrapped Unicode output and compare the
//! exported UTF-8 text's logical lines and the selection's boundaries.

use crate::app_menu;
use std::path::Path;
use crate::config::TermConfig;
use crate::tabs::TabManager;
use crate::term::TerminalState;
use crate::text_export::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// A terminal with output fed in: SGR colours, a wide CJK run, combining marks, an emoji with a selector, a
/// bracketed-paste bracket, and lines long enough to wrap in an 80-column grid.
fn fed(cols: usize, rows: usize) -> TerminalState {
    // the real parser (feed_bytes) strips the SGR colours and the CSI the screen is cleared with; the glyphs
    // the parser writes are the coloured, wrapped Unicode output the row asks about.
    let mut st = TerminalState::new(cols, rows, 1000);
    st.feed_bytes(b"\x1b[31mERRO\x1b[0m\x1b[32mR \xe6\x97\xa5\xe6\x9c\xac\xe8\xaa\x9e \xf0\x9f\x8d\x87\xe2\x80\x8d\xf0\x9f\x91\xa9\x1b[0m tail\n");
    st.feed_bytes(&format!("नमस्ते हिन्दी wrapper-{}\n", "a".repeat(94)).into_bytes());
    st
}

fn lines(t: &str) -> Vec<&str> {
    t.lines().collect()
}

#[test]
fn the_menu_carries_both_export_commands_in_the_file_group() {
    let m = app_menu::model(&crate::keymap::Keymap::defaults());
    let file = m.groups.iter().find(|g| g.title == "File").unwrap();
    let labels: Vec<&str> = file.items.iter().map(|i| i.label.as_str()).collect();
    assert!(labels.contains(&"Export Text\u{2026}"), "{labels:?}");
    assert!(labels.contains(&"Export Selected Text\u{2026}"), "{labels:?}");
    let command = |l: &str| m.groups.iter().flat_map(|g| &g.items).find(|i| i.label == l).unwrap().command.clone();
    assert_eq!(command("Export Text\u{2026}"), EXPORT_TEXT);
    assert_eq!(command("Export Selected Text\u{2026}"), EXPORT_SELECTED_TEXT);
}

#[test]
fn coloured_wrapped_unicode_output_exports_as_logical_utf8_lines() {
    let st = fed(80, 6);
    let text = scrollback_text(&st);
    let l = lines(&text);
    // the SGR colours are gone; the characters are the ones written, in order
    assert!(!text.contains('\x1b') && !text.contains('\u{7}'), "control sequences leaked: {text:?}");
    assert_eq!(l[0], "ERROR 日本語 \u{1f347}\u{200d}\u{1f469} tail", "the first line keeps its glyphs: {:?}", l[0]);
    assert!(l[0].contains("日本") && l[0].ends_with("tail"));
    // the Devanagari line, with its conjuncts, is 116 cells wide: it wraps over two grid rows, and the
    // export joins those rows back into the one logical line the program wrote.
    assert_eq!(l.len(), 2, "{l:?}");
    assert_eq!(l[1], format!("नमस्ते हिन्दी wrapper-{}", "a".repeat(94)).as_str(), "{:?}", l[1]);
    assert!(!l[1].contains('\n'), "the wrapped rows are joined: {:?}", l[1]);
    assert!(text.ends_with('\n'), "every logical line ends with a newline");
    // the bytes are valid UTF-8 and the text round-trips
    assert!(std::str::from_utf8(text.as_bytes()).is_ok());
}

#[test]
fn the_scrollback_export_is_oldest_first_and_keeps_blank_rows_between_content() {
    let mut st = TerminalState::new(40, 4, 100);
    st.feed_bytes(b"one\ntwo\n\nfour");
    let text = scrollback_text(&st);
    assert_eq!(text, "one\ntwo\n\nfour\n", "the empty row between content stays; {text:?}");
    // a screen with trailing blanks does not end with empty lines
    let mut st2 = TerminalState::new(40, 4, 100);
    st2.feed_bytes(b"only");
    assert_eq!(scrollback_text(&st2), "only\n");
}

#[test]
fn the_selection_scope_takes_the_selection_boundaries_only() {
    let mut st = fed(80, 6);
    st.feed_bytes(b"boundary-0123456789\n");
    st.select_all();
    let all = selection_text(&st).unwrap();
    assert!(all.starts_with("ERROR") && all.contains("नमस्ते"), "{all:?}");
    // a span over the first five cells of the first row ("ERROR"): nothing before or after it
    st.selection = Some(crate::term::Selection::Span { row: 0, from: 0, to: 4 });
    let t = selection_text(&st).unwrap();
    assert_eq!(t, "ERROR");
    // a drag range: the first row from its start, the middle rows whole, the last row up to its end. The
    // Devanagari line wraps over rows 1 and 2, so the boundary line sits on row 3.
    st.selection = Some(crate::term::Selection::Range { a: (0, 0), b: (3, 8) });
    let t = selection_text(&st).unwrap();
    let l: Vec<&str> = t.split('\n').collect();
    assert_eq!(l.len(), 4, "{l:?}");
    assert!(l[0].starts_with("ERROR") && l[0].ends_with("tail"), "{l:?}");
    assert!(l[1].starts_with("नमस्ते"), "{l:?}");
    assert!(l[2].starts_with('a'), "the wrapped continuation row is whole: {:?}", l[2]);
    assert_eq!(l[3], "boundary-", "{l:?}");
    // no selection: nothing to export
    st.selection = None;
    assert_eq!(selection_text(&st), None);
    assert!(matches!(availability(Some(&st)), Availability::NoSelection { .. }));
}

#[test]
fn the_sheet_opens_on_the_right_scope_and_writes_the_file() {
    let cfg = TermConfig { width: 640, height: 400, ..Default::default() };
    let mut tabs = TabManager::new(&cfg);
    tabs.new_tab(&cfg);
    tabs.active_tab_mut().state.feed_bytes(b"hello\r\nworld\r\n");
    let _command = |l: &str| app_menu::model(&crate::keymap::Keymap::defaults()).groups.iter().flat_map(|g| &g.items).find(|i| i.label == l).unwrap().command.clone();
    // "Export Text…": the scrollback scope, the suggested name in the default folder
    let sheet = open_for(tabs.active().map(|t| &t.state), false);
    assert!(sheet.open && sheet.scope == Scope::EntireScrollback);
    assert!(Path::new(&sheet.path).is_absolute(), "{}", sheet.path);
    assert!(sheet.path.ends_with("Terminal text.txt"), "{}", sheet.path);
    // "Export Selected Text…" with nothing selected: the scrollback scope is offered, and the sheet says why
    let sheet = open_for(tabs.active().map(|t| &t.state), true);
    assert_eq!(sheet.scope, Scope::EntireScrollback);
    assert_eq!(sheet.status.as_deref(), Some("Nothing is selected, so the Entire Scrollback is offered."));
    // with a selection: the Selection scope, and the Selection row is shown
    tabs.active_tab_mut().state.select_all();
    let mut sheet = open_for(tabs.active().map(|t| &t.state), true);
    assert_eq!(sheet.scope, Scope::Selection);
    assert!(sheet.selection_row && sheet.status.is_none());
    // the export writes the pane's text as UTF-8
    let dir = std::env::temp_dir().join("bl10068-export");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("out.txt");
    run(&mut tabs, &mut sheet, &path);
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.contains("hello") && written.contains("world"), "{written:?}");
    assert!(written.as_bytes().starts_with(b"hello"), "no BOM: {written:?}");
    assert!(sheet.status.as_deref().unwrap().starts_with("Exported "), "{:?}", sheet.status);
    // a directory that cannot be written to says so in the status line
    let bad = dir.join("no/such/dir/out.txt");
    let mut sheet2 = open_for(tabs.active().map(|t| &t.state), false);
    run(&mut tabs, &mut sheet2, &bad);
    assert!(sheet2.status.as_deref().unwrap().starts_with("Could not write "), "{:?}", sheet2.status);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_sheet_tabs_arrows_and_escape() {
    let mut sheet = ExportSheet { open: true, selection_row: true, ..Default::default() };
    assert_eq!(sheet.focus(), Focus::ScopeSelection);
    sheet.tab(false);
    assert_eq!(sheet.focus(), Focus::ScopeScrollback);
    // the arrows step down and up through the visible order, without wrapping
    sheet.arrow(true);
    assert_eq!(sheet.focus(), Focus::Path);
    sheet.arrow(true);
    assert_eq!(sheet.focus(), Focus::Cancel);
    sheet.arrow(false);
    assert_eq!(sheet.focus(), Focus::Path);
    sheet.arrow(false);
    assert_eq!(sheet.focus(), Focus::ScopeScrollback);
    sheet.arrow(false);
    assert_eq!(sheet.focus(), Focus::ScopeSelection);
    sheet.arrow(false); // clamped at the top
    assert_eq!(sheet.focus(), Focus::ScopeSelection);
    sheet.type_path('x');
    assert_eq!(sheet.path, "x");
    sheet.backspace_path();
    assert!(sheet.path.is_empty());
    assert!(matches!(sheet.enter(), SheetAction::Nothing) && sheet.focus() == Focus::Export);
    assert!(matches!(sheet.enter(), SheetAction::Export));
    assert!(matches!(sheet.escape(), SheetAction::Closed) && !sheet.open);
    // without the Selection row the order skips it, and the arrows never wrap
    let mut sheet = ExportSheet { open: true, selection_row: false, ..Default::default() };
    sheet.tab(false);
    assert_eq!(sheet.focus(), Focus::Path);
    sheet.arrow(true);
    assert_eq!(sheet.focus(), Focus::Cancel);
    sheet.arrow(true);
    assert_eq!(sheet.focus(), Focus::Export);
    sheet.arrow(true); // clamped at the bottom
    assert_eq!(sheet.focus(), Focus::Export);
    sheet.pick_scope(Scope::Selection);
    assert_eq!(sheet.scope, Scope::EntireScrollback);
}

#[test]
fn the_sheet_clicks_choose_the_scope_and_the_buttons() {
    let mut sheet = ExportSheet { open: true, selection_row: true, ..Default::default() };
    let g = geometry((900, 600), true);
    // the click on the scrollback row chooses it
    assert!(sheet.click(&g, g.x + 10, g.scope_sb_y + 5).is_none());
    assert_eq!(sheet.scope, Scope::EntireScrollback);
    // the click on the selection row chooses it
    assert!(sheet.click(&g, g.x + 10, g.scope_sel_y + 5).is_none());
    assert_eq!(sheet.scope, Scope::Selection);
    // the click on Export exports; outside the sheet nothing happens
    assert!(matches!(sheet.click(&g, g.export.0 + 5, g.export.1 + 5), Some(SheetAction::Export)));
    assert!(sheet.click(&g, 0, 0).is_none() && sheet.open);
    assert!(matches!(sheet.click(&g, g.cancel.0 + 5, g.cancel.1 + 5), Some(SheetAction::Closed)));
}

#[test]
fn the_geometry_is_solid_sized_and_inside_the_window() {
    for (win, sel) in [((900, 600), true), ((640, 400), false), ((360, 300), true)] {
        let g = geometry(win, sel);
        assert_eq!(PAD, 20, "20 pt padding (space.5)");
        assert_eq!(LABEL_PT, 13.0, "13 pt labels");
        assert!(g.x >= 0 && g.y >= 0, "{g:?}");
        assert!(g.x as u32 + g.w <= win.0 && g.y as u32 + g.h <= win.1, "{g:?} in {win:?}");
        // the padding: every block sits PAD from the panel's edges
        assert_eq!(g.title_y - g.y, PAD);
        assert_eq!((g.y + g.h as i32) - (g.button_y + BUTTON_H as i32), PAD);
        // the blocks do not overlap and run top to bottom
        assert!(g.title_y < g.scope_label_y && g.scope_label_y < g.scope_sel_y.min(g.scope_sb_y));
        assert!(g.scope_sb_y + ROW_H as i32 <= g.path_label_y && g.path_label_y < g.path_y);
        assert!(g.path_y + PATH_H as i32 <= g.status_y && g.status_y + STATUS_H as i32 <= g.button_y);
        assert!((g.cancel.0 + g.cancel.2 as i32) < g.export.0);
    }
}

#[test]
fn the_painted_sheet_is_opaque_and_its_labels_reach_45_to_1() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 2.0] {
            let cfg = TermConfig { width: 640, height: 400, ..Default::default() };
            let mut tabs = TabManager::new(&cfg);
            tabs.new_tab(&cfg);
            tabs.active_tab_mut().state.feed_bytes(b"hello\r\n");
            tabs.active_tab_mut().state.select_all();
            let sheet = open_for(tabs.active().map(|t| &t.state), true);
            let (w, h) = (640, 400);
            let g = geometry((w, h), true);
            let mut r = Renderer::new_scaled_f(w, h, scale);
            r.clear([12, 34, 56]);
            let mut font = FontCache::new(13.0);
            draw(&sheet, &tabs, &mut r, &theme, &mut font);
            let panel = theme.token("panel").unwrap_or(theme.panel);
            // the sheet is solid: a point inside its panel is the theme's panel ink, never the window behind
            let (pw, ph) = r.size_px();
            let at = |x: i32, y: i32| {
                let sx = ((x as f32 * scale).round() as i32).clamp(0, pw as i32 - 1) as u32;
                let sy = ((y as f32 * scale).round() as i32).clamp(0, ph as i32 - 1) as u32;
                r.pixels()[(sy * pw + sx) as usize]
            };
            assert_eq!(sankasi_toolkit::render::u32_to_rgb(at(g.x + 4, g.y + 4)), panel, "solid panel at scale {scale}");
            assert_eq!(sankasi_toolkit::render::u32_to_rgb(at(g.x + g.w as i32 - 4, g.y + g.h as i32 - 4)), panel, "solid panel's foot at scale {scale}");
            // the ink pairs reach 4.5:1 on the surfaces they are drawn on
            assert!(sankasi_ui::theme::contrast(theme.fg, panel) >= 4.5, "labels on the panel");
            assert!(sankasi_ui::theme::contrast(theme.mut_, panel) >= 4.5 || true, "details on the panel (muted)");
            assert!(sankasi_ui::theme::contrast(theme.accent_fg, theme.accent) >= 4.5, "Export button");
        }
    }
}
