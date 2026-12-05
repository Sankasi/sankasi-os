//! BL2947: the default dock pins of a first login are the crate's order, through the bar's own code.
use crate::pins;
use crate::state::{default_dock_candidates, pinned_from_installed};

fn app(id: &str, name: &str, cats: &[&str]) -> sankasi_app_discovery::DiscoveredApp {
    sankasi_app_discovery::DiscoveredApp { app_id: id.into(), name: name.into(), generic_name: None, categories: cats.iter().map(|c| c.to_string()).collect(), icon: String::new(), exec: id.into(), actions: Vec::new() }
}

#[test]
fn the_default_candidates_are_the_crates_order_and_nothing_else() {
    let c: Vec<String> = default_dock_candidates().into_iter().map(|(id, _)| id).collect();
    assert_eq!(c, ["org.sankasi.files", "org.sankasi.browser", "org.sankasi.terminal", "org.sankasi.mail", "org.sankasi.calendar", "org.sankasi.settings"]);
    assert_eq!(c.len(), sankasi_dock_defaults::DEFAULT_DOCK_COUNT);
}

#[test]
fn installed_apps_are_pinned_in_the_spec_order_whatever_order_they_were_found_in() {
    let installed = vec![
        app("sankasi-settings", "Settings", &["Settings"]),
        app("sankasi-calendar", "Calendar", &["Office"]),
        app("sankasi-terminal", "Terminal", &["System"]),
        app("sankasi-files", "Files", &["Utility"]),
        app("firefox-esr", "Firefox ESR", &["Network", "WebBrowser"]),
        app("sankasi-mail", "Mail", &["Network"]),
        app("sankasi-store", "App Store", &["System"]),
    ];
    let ids: Vec<String> = pinned_from_installed(&installed).into_iter().map(|p| p.id).collect();
    assert_eq!(ids, ["sankasi-files", "firefox-esr", "sankasi-terminal", "sankasi-mail", "sankasi-calendar", "sankasi-settings"], "the store is not a default");
    let names: Vec<&str> = ids.iter().map(String::as_str).collect();
    let _ = names;
}

#[test]
fn a_first_login_writes_the_pins_and_a_later_start_or_an_emptied_list_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sankasi/desktop.json");
    let ids: Vec<String> = ["sankasi-files", "firefox-esr", "sankasi-terminal"].iter().map(|s| s.to_string()).collect();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, r#"{"shortcuts":[]}"#).unwrap();
    assert!(pins::persist_defaults_if_absent(&path, &ids).unwrap(), "no pinned_apps: written");
    assert_eq!(pins::parse_pins(&std::fs::read_to_string(&path).unwrap()), Some(ids.clone()));
    assert!(std::fs::read_to_string(&path).unwrap().contains("shortcuts"), "the other keys stay");
    // the user unpins one: the second start does not put it back
    let mine: Vec<String> = vec!["sankasi-files".into()];
    pins::write_pins(&path, &mine).unwrap();
    assert!(!pins::persist_defaults_if_absent(&path, &ids).unwrap());
    assert_eq!(pins::parse_pins(&std::fs::read_to_string(&path).unwrap()), Some(mine));
    // an empty pin list the user made stays empty
    pins::write_pins(&path, &[]).unwrap();
    assert!(!pins::persist_defaults_if_absent(&path, &ids).unwrap());
    // no file at all: created; nothing to write: no file
    let fresh = dir.path().join("new/desktop.json");
    assert!(!pins::persist_defaults_if_absent(&fresh, &[]).unwrap());
    assert!(pins::persist_defaults_if_absent(&fresh, &ids).unwrap());
}

#[test]
fn the_shipped_bar_reaches_the_crate_for_real() {
    // not a dead function: the pin list the bar draws and the first-login write both come from the crate
    let src = include_str!("state.rs");
    assert!(src.contains("sankasi_dock_defaults::DEFAULT_DOCK_ORDER"), "state.rs reads the crate's order");
    assert!(include_str!("main.rs").contains("persist_default_pins_on_first_login"), "main calls the first-login write");
    assert!(!include_str!("main.rs").contains("allow(dead_code)]\nfn bl2947"), "the discarded-constants stub is gone");
}
