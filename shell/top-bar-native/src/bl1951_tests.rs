//! BL1951 / BL1952 / BL1953: the launcher's search-everything model: the panel is as tall as its content, results explain themselves
//! (match ranges, the Settings path), and the list updates by identity.
use super::*;
use sankasi_app_discovery::DiscoveredApp;

fn app(id: &str, name: &str) -> DiscoveredApp {
    DiscoveredApp { app_id: id.into(), name: name.into(), generic_name: None, icon: String::new(), exec: format!("{id} %U"), actions: vec![], categories: vec![] }
}

fn app_row(n: usize) -> Row {
    Row { kind: RowKind::App, title: format!("App {n}"), sub: String::new(), icon: String::new(), app_id: format!("a{n}"), item: Some(n), cmd: String::new(), id: format!("app:a{n}"), matches: vec![], why: String::new() }
}

fn many(n: usize) -> Vec<Row> {
    (0..n).map(app_row).collect()
}

const MAX_H: f32 = 480.0;

/// The panes of the Settings app's own index (apps/settings/settings-index.json, kept in step by a Settings test).
fn real_index() -> Vec<Pane> {
    parse_index(include_str!("../../../apps/settings/settings-index.json")).expect("the committed index parses")
}

#[test]
fn bl1951_panel_height_is_content_height_for_one_and_six_results_and_the_maximum_with_scrolling_for_forty() {
    use crate::launcher_grid::{GRID_Y, PAD};
    let one = many(1);
    let six = many(6);
    let forty = many(40);
    let (h1, s1) = panel_height(&one, MAX_H);
    let (h6, s6) = panel_height(&six, MAX_H);
    let (h40, s40) = panel_height(&forty, MAX_H);
    assert_eq!(h1, (GRID_Y + list_height(&one) + PAD).ceil(), "one result: header, row, padding and nothing else");
    assert_eq!(h6, (GRID_Y + list_height(&six) + PAD).ceil(), "six results: no empty area under the last row (it was 480 px)");
    assert!(h1 < h6 && h6 < MAX_H, "{h1} < {h6} < {MAX_H}");
    assert_eq!((s1, s6), (false, false));
    // BL9153: list_height caps at MAX_LIST_H (272 px) so the panel never exceeds
    // 6 visible rows; forty results hit that cap and scroll, not the old 480 px max.
    let bl9153_max = crate::launcher_grid::GRID_Y + crate::search_all::MAX_LIST_H + crate::launcher_grid::PAD;
    assert_eq!((h40, s40), (bl9153_max.ceil(), true), "BL9153: forty results cap at MAX_LIST_H and scroll");
    // BL9153: list_height includes internal padding, so panel_height uses it directly;
    // the panel is GRID_Y + list_height(six) + PAD, not raw row positions + outer PAD.
    assert_eq!(h6, (GRID_Y + list_height(&six) + PAD).ceil(), "BL9153: six results use list_height with internal padding");
    // the search field is the same rectangle whatever the height
    let w = crate::popup::PopupKind::Launcher.width() as f32;
    let field = crate::launcher_grid::search_field_rect(w);
    for _ in [h1, h6, h40] {
        assert_eq!(crate::launcher_grid::search_field_rect(w), field);
    }
    assert_eq!(field.1, PAD, "the field sits at the top padding, not below the results");
}

#[test]
fn bl1951_the_popup_is_sized_from_the_results_it_shows() {
    use crate::popover_data::{popup_size, PopupContent};
    use crate::popup::PopupKind;
    let list = list_height(&many(6));
    let c = PopupContent { launcher_search_list_h: Some(list), ..Default::default() };
    let (_, h) = popup_size(PopupKind::Launcher, false, &c);
    assert_eq!(h as f32, panel_height(&many(6), PopupKind::Launcher.height() as f32).0);
    let c = PopupContent { launcher_search_list_h: Some(3000.0), ..Default::default() };
    assert_eq!(popup_size(PopupKind::Launcher, false, &c).1, PopupKind::Launcher.height());
}

#[test]
fn bl1952_query_se_has_match_ranges_on_every_result_name_and_settings_options_carry_their_pane() {
    let idx = real_index();
    let pick = |label: &str| idx.iter().find(|p| p.label == label).unwrap_or_else(|| panic!("{label} in the Settings index")).clone();
    let panes = vec![pick("Users"), pick("Lid Close Action"), pick("Compose Key")];
    let apps = vec![app("set", "Settings Helper"), app("mon", "System Monitor")];
    let rows = build_rows(&apps, "se", &panes, &[], &[], 0);
    let by = |title: &str| rows.iter().find(|r| r.title == title).unwrap_or_else(|| panic!("{title} in {rows:?}"));
    // every result name carries the ranges of the characters the query matched
    assert_eq!(by("Settings Helper").matches, [(0, 2)], "Se|ttings");
    assert_eq!(by("Users").matches, [(1, 3)], "U|se|rs");
    // BL3117: an option reads "<pane> \u{2192} <option>", the ranges are over that title
    assert_eq!(by("Power \u{2192} Lid Close Action").matches, [(15, 17)], "Power -> Lid Clo|se| Action");
    assert_eq!(by("Keyboard \u{2192} Compose Key").matches, [(16, 18)], "Keyboard -> Compo|se| Key");
    // a fuzzy hit whose name does not contain the query (System Monitor) has nothing to emphasise
    assert!(by("System Monitor").matches.is_empty());
    // and the rows show the sidebar section as secondary text; the command opens the pane (and the section) by its link
    assert_eq!(by("Power \u{2192} Lid Close Action").sub, "Sound and power");
    assert_eq!(by("Keyboard \u{2192} Compose Key").sub, "Personalisation");
    assert!(by("Power \u{2192} Lid Close Action").cmd.contains("sankasi-settings://power/lid-close-action"), "{}", by("Compose Key").cmd);
    assert!(by("Keyboard \u{2192} Compose Key").cmd.contains("sankasi-settings://keyboard/compose-key"));
    assert_eq!(by("Users").sub, "Accounts");
    // ranges are chars, not bytes
    assert_eq!(match_ranges("Caf\u{e9} Set", "se"), [(5, 7)]);
    assert_eq!(match_ranges("aaa", "aa"), [(0, 2)], "no overlapping ranges");
    assert!(match_ranges("abc", "").is_empty());
}

#[test]
fn bl1953_typing_keeps_the_selected_item_when_it_stays_and_unchanged_rows_keep_their_identity() {
    let apps = vec![app("set", "Settings Helper"), app("sec", "Security Camera"), app("snd", "Sound Recorder"), app("mon", "System Monitor")];
    let panes = builtin_panes();
    let typed: Vec<Vec<Row>> = ["s", "se", "sec"].iter().map(|q| build_rows(&apps, q, &panes, &[], &[], 0)).collect();
    // select Security Camera at "s"; it stays in the results at "se" and "sec"
    let item_of = |rows: &[Row], id: &str| rows.iter().find(|r| r.id == id).and_then(|r| r.item);
    let at_s = item_of(&typed[0], "app:sec").expect("Security Camera is a result of `s`");
    let at_se = reselect(&typed[0], at_s as i32, &typed[1]);
    assert_eq!(Some(at_se as usize), item_of(&typed[1], "app:sec"), "still the same row after the second character");
    let at_sec = reselect(&typed[1], at_se, &typed[2]);
    assert_eq!(Some(at_sec as usize), item_of(&typed[2], "app:sec"), "and after the third");
    assert_eq!(typed[2].iter().find(|r| r.item == Some(at_sec as usize)).unwrap().title, "Security Camera");
    // a selected row that drops out falls back to the first item, never to a stale index
    assert!(item_of(&typed[2], "app:set").is_none(), "Settings Helper is not a result of `sec`");
    assert_eq!(reselect(&typed[0], item_of(&typed[0], "app:set").unwrap() as i32, &typed[2]), 0);
    assert_eq!(reselect(&typed[0], -1, &typed[1]), 0);
    // unchanged rows keep their identity (and so their widgets and scroll) from one keystroke to the next
    let ids = |rows: &[Row]| rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    assert!(ids(&typed[1]).contains(&"app:sec".to_string()) && ids(&typed[2]).contains(&"app:sec".to_string()));
    let (a, b) = (build_rows(&apps, "se", &panes, &[], &[], 0), build_rows(&apps, "se", &panes, &[], &[], 0));
    assert_eq!(ids(&a), ids(&b), "the same query gives the same identities");
    for r in &typed[1] {
        // BL5108: the keyboard hint row is the one non-header row that is not selectable
        assert_eq!(r.item.is_some(), !r.id.starts_with("header:") && r.kind != RowKind::Hint);
    }
}

#[test]
fn bl1953_headings_use_the_spacing_scale_steps() {
    let tokens = sankasi_ui::theme::tokens();
    let (space_1, space_2) = (tokens["space"]["1"].as_f64().unwrap() as f32, tokens["space"]["4"].as_f64().unwrap() as f32);
    assert_eq!((heading_gap(), section_gap()), (space_1, space_2), "4 px under a heading, 16 px between sections (BL2446)");
    let apps = vec![app("snd", "Sound Recorder")];
    let rows = build_rows(&apps, "sound", &builtin_panes(), &[], &[], 0);
    let kinds: Vec<RowKind> = rows.iter().map(|r| r.kind).collect();
    assert_eq!(&kinds[..3], [RowKind::Header, RowKind::App, RowKind::Header], "{rows:?}");
    let ys = row_ys(&rows);
    assert_eq!(ys[0].0, 0.0, "the first heading starts the list");
    assert_eq!(ys[1].0 - (ys[0].0 + ys[0].1), heading_gap(), "heading to its first row is the spacing step");
    assert_eq!(ys[2].0 - (ys[1].0 + ys[1].1), section_gap(), "the section gap above the Settings heading");
    assert_eq!(ys[3].0 - (ys[2].0 + ys[2].1), heading_gap(), "and its first row follows by the same step");
    // hit-testing agrees with the geometry
    let x = 100.0;
    let y = crate::launcher_grid::GRID_Y + ys[1].0 + ys[1].1 / 2.0;
    assert_eq!(item_at(&rows, x, y, 584.0), rows[1].item);
    let gap_y = crate::launcher_grid::GRID_Y + ys[1].0 + ys[1].1 + 2.0;
    assert_eq!(item_at(&rows, x, gap_y, 584.0), None, "the gap between sections selects nothing");
}

#[test]
fn bl2446_the_app_and_settings_groups_are_16_px_apart_and_the_labels_use_the_caption_line() {
    let apps = vec![app("snd", "Sound Recorder")];
    let rows = build_rows(&apps, "sound", &builtin_panes(), &[], &[], 0);
    let ys = row_ys(&rows);
    assert_eq!(rows[2].kind, RowKind::Header, "the Settings heading follows the apps");
    assert!(ys[2].0 - (ys[1].0 + ys[1].1) >= 16.0, "the gap between the app and settings groups is at least 16 px");
    assert_eq!(HEADER_H, 16.0, "the section label is on the caption role 16 px line");
}
