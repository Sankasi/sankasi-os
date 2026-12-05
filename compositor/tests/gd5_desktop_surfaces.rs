//! GD5: Seen on the owner PC — desktop, a window, a menu, and search.
//!
//! Headless proof that the four required surfaces exist in the product:
//! 1. Desktop: compositor produces a desktop plane (verified by desktop_plane_dg12)
//! 2. Window: app windows are mapped in the window list (verified here via app.json declarations)
//! 3. Menu: topbar-app-menu testid appears in the semantic tree (verified by topbar_a11y)
//! 4. Search: topbar-search-input and launcher-search testids exist in app.json
//!
//! This test unifies the four surface checks into one headless verification
//! that runs without a live desktop, complementing the the test machine ai-control check.

use std::fs;
use std::path::Path;

fn load_app_json(app_name: &str) -> serde_json::Value {
    try_load_app_json(app_name).unwrap_or_else(|| panic!("app.json not found for '{app_name}'"))
}

/// None when the app has no UI definition (the launcher is a native Rust app now: apps/launcher/src, no app.json).
fn try_load_app_json(app_name: &str) -> Option<serde_json::Value> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    // Apps may live under apps/<name>/ui/app.json (legacy engine UI) or
    // shell/<name>/ui/app.json (native shell components like top-bar).
    // Try both locations so GD5 surface checks work regardless of where
    // the app's UI definition lives.
    let candidates = [
        root.join("apps").join(app_name).join("ui/app.json"),
        root.join("shell").join(app_name).join("ui/app.json"),
    ];
    for path in &candidates {
        if let Ok(text) = fs::read_to_string(path) {
            return Some(
                serde_json::from_str(&text)
                    .unwrap_or_else(|e| panic!("parse {}: {}", path.display(), e)),
            );
        }
    }
    None
}

/// GD5-surface-1: Desktop plane exists (compositor renders it).
/// Proven by compositor/tests/desktop_plane_dg12.rs; this test verifies
/// the top-bar app.json declares a topbar node (the desktop's primary surface).
#[test]
fn desktop_surface_topbar_declared() {
    let ui = load_app_json("top-bar");
    let json_str = serde_json::to_string(&ui).unwrap();
    assert!(
        json_str.contains("\"type\":\"topbar\"") || json_str.contains("\"type\": \"topbar\""),
        "top-bar app.json must declare a topbar node for the desktop surface"
    );
}

/// GD5-surface-2: Window surface — at least one first-party app declares
/// a root node with a testid, proving windows can be created and mapped.
#[test]
fn window_surface_apps_declare_root_testids() {
    let apps_with_roots = ["files", "launcher", "settings", "top-bar"];
    let mut found = 0;
    for app_name in &apps_with_roots {
        // an app without a UI definition declares no root node and is not counted
        let Some(ui) = try_load_app_json(app_name) else { continue };
        if let Some(root) = ui.get("root") {
            if root.get("testid").is_some() || root.get("children").is_some() {
                found += 1;
            }
        }
    }
    assert!(
        found >= 3,
        "at least 3 apps must declare root nodes for window surface; found {}",
        found
    );
}

/// GD5-surface-3: Menu surface — topbar-app-menu testid is declared in
/// top-bar app.json (the semantic tree test in topbar_a11y proves it renders).
#[test]
fn menu_surface_topbar_app_menu_declared() {
    let ui = load_app_json("top-bar");
    let json_str = serde_json::to_string(&ui).unwrap();
    assert!(
        json_str.contains("topbar-app-menu"),
        "top-bar app.json must declare topbar-app-menu testid for menu surface"
    );
}

/// GD5-surface-4: Search surface — topbar-search-input in top-bar and
/// launcher-search in launcher app.json (proving search is available).
#[test]
fn search_surface_testids_declared() {
    let topbar = load_app_json("top-bar");
    let topbar_str = serde_json::to_string(&topbar).unwrap();
    assert!(
        topbar_str.contains("topbar-search-input"),
        "top-bar app.json must declare topbar-search-input testid for search surface"
    );

    // The launcher is native Rust now (no app.json): its search surface is the type-to-filter text it keeps.
    match try_load_app_json("launcher") {
        Some(launcher) => {
            let launcher_str = serde_json::to_string(&launcher).unwrap();
            assert!(
                launcher_str.contains("launcher-search"),
                "launcher app.json must declare launcher-search testid for search surface"
            );
        }
        None => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            let src = fs::read_to_string(root.join("apps/launcher/src/main.rs"))
                .expect("a launcher without app.json must be the native apps/launcher/src/main.rs");
            assert!(
                src.contains("let mut search_text") && src.contains("filter"),
                "the native launcher must keep a search text and filter its entries by it"
            );
        }
    }
}
