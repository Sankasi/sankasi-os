//! BL9891 (owner/settings-mac-spotlight): the Spotlight page's switches gate the shipped
//! search. search_all_results is the one function the launcher's shipped redraw/state paths
//! call to build the result list (main.rs calls it from the search capsule and the results
//! panel), and it reads ~/.config/sankasi/search.json itself — these tests drive that exact
//! function with the file the Settings Spotlight pane would have written.

use super::*;

fn app(id: &str, name: &str) -> AppEntry {
    AppEntry {
        app_id: id.into(),
        name: name.into(),
        generic_name: None,
        icon_png: None,
        instance_count: 0,
        update_count: 0,
    }
}

fn apps() -> Vec<AppEntry> {
    vec![app("sankasi-terminal", "Terminal"), app("sankasi-files", "Files"), app("sankasi-music", "Music")]
}

fn write(body: &str) -> tempfile::NamedTempFile {
    use std::io::Write;
    let mut f = tempfile::NamedTempFile::new().unwrap();
    f.write_all(body.as_bytes()).unwrap();
    f
}

fn has(results: &[ActionResult], pred: impl Fn(&ActionResult) -> bool) -> bool {
    results.iter().any(pred)
}

/// BL9891: with no preferences file, the shipped search shows every kind (unchanged behaviour).
#[test]
fn bl9891_defaults_keep_every_result_kind() {
    search_prefs::set_test_path(Some(std::path::PathBuf::from("/nonexistent/bl9891.json")));
    let results = search_all_results(&apps(), "terminal", &std::collections::HashMap::new());
    assert!(has(&results, |r| matches!(r, ActionResult::App(_))), "apps still appear by default");
    let calc = search_all_results(&apps(), "2+2", &std::collections::HashMap::new());
    assert!(has(&calc, |r| matches!(r, ActionResult::Calculator(_))), "quick answers still appear by default");
    let panels = search_all_results(&apps(), "sound", &std::collections::HashMap::new());
    assert!(has(&panels, |r| matches!(r, ActionResult::SettingsPanel(_))), "menu-item rows still appear by default");
    search_prefs::set_test_path(None);
}

/// BL9891: "Results from System > Apps" off removes the app rows.
#[test]
fn bl9891_apps_switch_gates_the_app_section() {
    let f = write(r#"{"results_apps": false}"#);
    search_prefs::set_test_path(Some(f.path().to_path_buf()));
    let results = search_all_results(&apps(), "terminal", &std::collections::HashMap::new());
    assert!(
        !has(&results, |r| matches!(r, ActionResult::App(_))),
        "BL9891: with results_apps off the shipped search must show no app rows"
    );
    search_prefs::set_test_path(None);
}

/// BL9891: "Show Related Content" off removes the quick-answer row.
#[test]
fn bl9891_related_content_switch_gates_the_quick_answer() {
    let f = write(r#"{"show_related_content": false}"#);
    search_prefs::set_test_path(Some(f.path().to_path_buf()));
    let results = search_all_results(&apps(), "2+2", &std::collections::HashMap::new());
    assert!(
        !has(&results, |r| matches!(r, ActionResult::Calculator(_))),
        "BL9891: with Show Related Content off the shipped search must show no quick answer"
    );
    search_prefs::set_test_path(None);
}

/// BL9891: "Menu Items" off removes the Settings deep-link rows.
#[test]
fn bl9891_menu_items_switch_gates_the_settings_rows() {
    let f = write(r#"{"results_menu_items": false}"#);
    search_prefs::set_test_path(Some(f.path().to_path_buf()));
    let results = search_all_results(&apps(), "sound", &std::collections::HashMap::new());
    assert!(
        !has(&results, |r| matches!(r, ActionResult::SettingsPanel(_))),
        "BL9891: with Menu Items off the shipped search must show no settings rows"
    );
    search_prefs::set_test_path(None);
}

/// BL9891: "Files" off removes file rows, and with "Folders" off folder matches drop out
/// even while files stay (the heuristic behind the Folders switch).
#[test]
fn bl9891_folders_heuristic_separates_directories_from_files() {
    assert!(super::looks_like_folder("/home/me/Documents"));
    assert!(super::looks_like_folder("Projects/"));
    assert!(super::looks_like_folder("/"));
    assert!(!super::looks_like_folder("/home/me/report.pdf"));
    assert!(!super::looks_like_folder("notes.txt"));
    assert!(!super::looks_like_folder(".config"));
}

/// BL9891: the shipped function reads the preferences file on every call (wired, not dead code):
/// flipping the file between calls changes the result list without restarting anything.
#[test]
fn bl9891_shipped_path_reads_the_file_live() {
    let f = write(r#"{"results_apps": true}"#);
    search_prefs::set_test_path(Some(f.path().to_path_buf()));
    let before = search_all_results(&apps(), "music", &std::collections::HashMap::new());
    assert!(has(&before, |r| matches!(r, ActionResult::App(_))));
    use std::io::Write;
    f.reopen().unwrap().write_all(br#"{"results_apps": false}"#).unwrap();
    let after = search_all_results(&apps(), "music", &std::collections::HashMap::new());
    assert!(
        !has(&after, |r| matches!(r, ActionResult::App(_))),
        "BL9891: the search must follow the Settings flip live"
    );
    search_prefs::set_test_path(None);
}