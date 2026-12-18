//! BL10004 (settings/storage-pane-not-reachable, P0): VERIFY FAIL of BL9904 on PC5 (build 00f9b48):
//! "sankasi-settings --panel storage" opened About with its Storage card highlighted, and the sidebar had
//! no Storage row — the BL9904 page in panels/storage_summary.rs was built but could not be opened,
//! because no pane named `storage` was declared, so host/link.rs fell back to About.
//!
//! These tests drive the SHIPPED paths the failure named, not a model of them: the runtime pane set
//! (data/panes.toml + the glue binding + data/vocab/storage.toml) that main.rs's `--panel` handler
//! resolves against, the sidebar's built panel list, and the deep-link opener.

use crate::host::link::{self, PanelRequest};
use crate::host::sidebar::runtime_set;
use crate::panels::Panel;
use crate::state::PANELS;

/// The `--panel storage` command line the capture ran, resolved the way main.rs resolves it:
/// `landing(host::sidebar::runtime_set(), &req)`. It lands on the Storage pane, never About.
#[test]
fn bl10004_the_panel_flag_resolves_the_storage_pane_on_the_runtime_set() {
    let args: Vec<String> = ["sankasi-settings", "--panel", "storage"].iter().map(|s| s.to_string()).collect();
    let req = link::panel_request(&args).unwrap();
    let land = link::landing(runtime_set(), &req).unwrap();
    assert_eq!(land.url, "sankasi-settings://storage", "`--panel storage` must land on the Storage pane, not About");
    // the highlight form the disk-full banner uses
    let args: Vec<String> = ["sankasi-settings", "--panel", "storage", "--highlight", "cleanup"].iter().map(|s| s.to_string()).collect();
    let req = link::panel_request(&args).unwrap();
    let land = link::landing(runtime_set(), &req).unwrap();
    assert_eq!(land.url, "sankasi-settings://storage");
    assert_eq!(land.highlight, Some(link::CLEANUP_HIGHLIGHT));
}

/// The sidebar's built panel list carries the Storage row: a declared pane with a bound implementation
/// appears (host/sidebar.rs builds PANELS from the declarations and the ordering file).
#[test]
fn bl10004_the_sidebar_has_a_storage_row() {
    let storage = PANELS.iter().find(|p| crate::host::declaration::id_of(**p) == link::STORAGE_PANE);
    let storage = storage.unwrap_or_else(|| panic!("PANELS has no Storage row: {:?}", PANELS.iter().map(|p| p.label()).collect::<Vec<_>>()));
    assert!(matches!(storage, Panel::Storage), "the Storage row must be the bound Storage pane, got {:?}", storage.label());
    assert_eq!(storage.label(), "Storage");
    // and the deep link opens it into the running state
    let mut state = crate::state::SettingsState::new();
    link::open_in(&mut state, "sankasi-settings://storage").unwrap();
    assert!(matches!(PANELS[state.active_panel_index()], Panel::Storage), "the deep link must open the Storage pane");
}

/// The Storage pane's sections are reachable by link (the vocabulary file the declaration names), so a
/// search result or a `sankasi-settings://storage/<section>` link lands inside the pane at its section.
#[test]
fn bl10004_the_storage_sections_resolve_through_the_vocabulary() {
    let mut state = crate::state::SettingsState::new();
    let t = link::open_in(&mut state, "sankasi-settings://storage/cleanup-suggestions").unwrap();
    assert_eq!((t.pane.as_str(), t.section.as_deref()), ("storage", Some("Cleanup suggestions")));
    assert_eq!(state.highlight_option(), Some("Cleanup suggestions"));
    let t = link::open_in(&mut state, "sankasi-settings://storage/usage-breakdown").unwrap();
    assert_eq!(t.section.as_deref(), Some("Usage breakdown"));
    // and a section the pane does not draw is still the named error
    assert!(matches!(
        link::open_in(&mut state, "sankasi-settings://storage/no-such-section"),
        Err(link::LinkError::UnknownSection { .. })
    ));
}
