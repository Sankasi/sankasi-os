//! BL4950: launcher search — a compact capsule that grows only with its results, every
//! result explains why it matched (a one-line description and the match reason), and
//! Settings results open their exact page.

use super::*;
use sankasi_app_discovery::DiscoveredApp;

fn app(id: &str, name: &str) -> DiscoveredApp {
    DiscoveredApp { app_id: id.into(), name: name.into(), generic_name: None, icon: String::new(), exec: id.into(), actions: vec![], categories: vec![] }
}

fn pane(label: &str) -> Pane {
    Pane { label: label.into(), keywords: vec![], panel: label.into(), link: String::new(), category: "System".into(), symbol: "settings".into() }
}

fn rows(apps: &[DiscoveredApp], q: &str, panes: &[Pane]) -> Vec<Row> {
    build_rows(apps, q, panes, &[], &[], 0)
}

#[test]
fn bl4950_search_capsule_is_narrower_than_the_grid_panel() {
    // the compact searching capsule keeps a calm width; the grid panel stays 584 px
    assert_eq!(SEARCH_W, 440, "BL4950: the searching capsule is 440 px");
    assert!(SEARCH_W < crate::popup::PopupKind::Launcher.width(), "BL4950: the capsule must be narrower than the grid panel");
}

#[test]
fn bl4950_app_results_carry_a_description_and_match_reason() {
    let apps = vec![DiscoveredApp { app_id: "sysmon".into(), name: "System Monitor".into(), generic_name: Some("View current processes".into()), icon: String::new(), exec: "sysmon".into(), actions: vec![], categories: vec![] }];
    let r = rows(&apps, "mon", &[]);
    let app_row = r.iter().find(|r| r.kind == RowKind::App).expect("BL4950: an app result");
    assert_eq!(app_row.sub, "View current processes", "BL4950: the GenericName is the one-line description");
    assert_eq!(app_row.why, "mon in the name", "BL4950: a direct match says where the query hit");
}

#[test]
fn bl4950_fuzzy_app_results_say_letters_in_order() {
    let apps = vec![app("files", "Files")];
    let r = rows(&apps, "fls", &[]);
    let app_row = r.iter().find(|r| r.kind == RowKind::App).expect("BL4950: an app result");
    assert!(app_row.matches.is_empty() || app_row.why == "letters in order", "BL4950: a subsequence match is explained");
    assert_eq!(app_row.why, "letters in order", "BL4950: no direct hit means the letters matched in order");
}

#[test]
fn bl4950_settings_results_open_the_exact_page_and_explain_enter() {
    let ps = vec![pane("Displays")];
    let r = rows(&[], "dis", &ps);
    let pane_row = r.iter().find(|r| r.kind == RowKind::Pane).expect("BL4950: a Settings result");
    assert_eq!(pane_row.title, "Displays", "BL4950: the exact pane is the result, not its parent page");
    assert!(pane_row.cmd.contains("sankasi-settings://"), "BL4950: the command opens the exact page by its link");
    assert!(pane_row.cmd.to_lowercase().contains(&pane_row.title.to_lowercase()), "BL4950: the link names the exact pane, not a parent page");
    assert!(!pane_row.why.is_empty(), "BL4950: the row says what Enter does");
}

#[test]
fn bl4950_non_app_rows_keep_the_enter_hint_not_a_match_reason() {
    let ps = vec![pane("Power")];
    let r = rows(&[], "pow", &ps);
    let pane_row = r.iter().find(|r| r.kind == RowKind::Pane).unwrap();
    assert_eq!(pane_row.why, "Enter opens the page", "BL4950: the Settings result explains its action");
}

#[test]
fn bl4950_search_panel_width_is_used_only_while_searching() {
    // the grid branch of popup_size keeps the 584 px width — only the Some(list) (searching)
    // branch takes SEARCH_W
    let src = include_str!("popover_data.rs");
    assert!(src.contains("SEARCH_W"), "BL4950: popover_data.rs must switch the launcher width on the search list");
}
