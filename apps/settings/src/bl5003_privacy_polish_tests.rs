//! BL5003 (ux/settings-polish-privacy, P1): macOS-parity polish of the Privacy & Security page.
//! The gaps fixed (macOS System Settings > Privacy & Security as the reference):
//! 1. Search keywords: Settings search finds every control on the page — each rendered
//!    row is a vocabulary section, so a query lands on the control, not just the pane.
//! 2. Clear descriptions: each section header carries the one-line description macOS
//!    shows under its group title (drawn as muted text under the header).
//! 3. Honest empty state: the clipboard-history list says so when there is no history
//!    instead of rendering nothing.

use crate::host::vocabulary;
use crate::panels::Panel;
use crate::state::{keywords_of, options_of};

/// Every control row the page renders must be reachable by search: the vocabulary
/// sections are the options_of result search matches against, so each drawn label
/// must be one of them.
#[test]
fn bl5003_every_privacy_security_control_is_a_search_section() {
    let sections = options_of(&Panel::PrivacySecurity);
    for label in [
        "Lock after inactivity",
        "Lock on suspend",
        "Notifications on lock screen",
        "Restore apps from last session",
        "Automatic security updates",
        "Location services",
        "Diagnostic data",
        "Keep clipboard history (Super+V)",
        "Clear history",
        "Automatically delete Trash items older than",
        "Keep each app's logs for",
        "Lock session on card removal",
        "Ask Sankasi",
        "Allow network backends",
        "Disk Encryption",
    ] {
        assert!(sections.contains(&label), "BL5003: the Privacy & Security control {label:?} is not searchable - it is missing from data/vocab/privacy-security.toml");
    }
}

/// Search for each control by its macOS-parity keyword lands on the pane with that
/// option matched (case-insensitive substring over label + keywords + options).
#[test]
fn bl5003_search_finds_the_controls_by_their_keywords() {
    for (query, want) in [
        ("clipboard", "Keep clipboard history (Super+V)"),
        ("trash", "Automatically delete Trash items older than"),
        ("location", "Location services"),
        ("encryption", "Disk Encryption"),
        ("smart card", "Lock session on card removal"),
        ("diagnostic", "Diagnostic data"),
    ] {
        let results = crate::state::SettingsState::search_panels(query);
        let hit = results.iter().find(|r| {
            r.label == "Privacy & Security" && r.option_match.map(|o| o.contains(want) || want.contains(o)).unwrap_or(false)
        });
        assert!(hit.is_some(), "BL5003: searching {query:?} must reach the Privacy & Security control {want:?}, got {:?}",
            results.iter().filter(|r| r.label == "Privacy & Security").collect::<Vec<_>>());
    }
}

/// Each section of the page has a one-line description drawn under its header
/// (macOS shows a purpose line under every group title). The description table
/// covers every section header draw_privacy_security emits.
#[test]
fn bl5003_every_privacy_security_section_has_a_description() {
    for header in [
        "SCREEN LOCK", "SESSION", "UPDATES", "PRIVACY", "CLIPBOARD HISTORY",
        "TRASH", "LOG RETENTION", "SMART CARD", "ASK SANKASI", "ASK SANKASI PLANNER", "DISK ENCRYPTION",
    ] {
        assert!(crate::panels::privacy_section_description(header).is_some(), "BL5003: the section {header:?} has no description line");
    }
    // and the descriptions are non-empty, real sentences
    assert!(crate::panels::privacy_section_description("DISK ENCRYPTION").unwrap().len() > 20);
}

/// The clipboard-history card renders an honest empty state: when the compositor
/// has no entries the card shows a muted line instead of nothing.
#[test]
fn bl5003_clipboard_history_empty_state_is_honest() {
    let empty = crate::panels::clipboard_history_empty_text();
    assert!(empty.contains("No clipboard history"), "BL5003: the empty state must say so, got {empty:?}");
}
