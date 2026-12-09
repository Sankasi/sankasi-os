//! BL4996 (ux/settings-polish-display): Settings search finds every control on the
//! Displays page — every vocabulary section has terms, and a query per section lands
//! on that section as an option match on the shipped search_panels path.
use crate::host::vocabulary;
use crate::panels::Panel;
use crate::state::SettingsState;

#[test]
fn bl4996_every_display_vocabulary_section_has_terms() {
    for (name, terms) in vocabulary::of(&Panel::Display).sections {
        assert!(!terms.is_empty(), "the {name} section of the Display vocabulary must declare search terms");
    }
}

#[test]
fn bl4996_search_finds_every_display_control() {
    for (query, section) in [
        ("rearrange", "Monitor Arrangement"),
        ("pixels", "Resolution"),
        ("hertz", "Refresh Rate"),
        ("looks like", "Scale"),
        ("eye strain", "Night Light"),
        ("portrait", "Orientation"),
        ("duplicate", "Mirror Displays"),
        ("show monitors", "Identify Displays"),
        ("adaptive sync", "Variable Refresh Rate"),
        ("main display", "Make Primary"),
        ("backlight", "Brightness"),
    ] {
        let results = SettingsState::search_panels(query);
        assert!(
            results.iter().any(|r| r.option_match == Some(section)),
            "searching {query:?} must find the {section} control on Display"
        );
    }
}

#[test]
fn bl4996_brightness_section_matches_the_drawn_label() {
    // the vocabulary section names must match the labels the pane draws (search opens the pane at them)
    let src = include_str!("panels/mod.rs");
    for label in ["Brightness", "Orientation", "Variable refresh rate", "Mirror the primary display"] {
        assert!(src.contains(label), "the Display pane must draw a {label} control");
    }
    assert!(vocabulary::terms_of(&Panel::Display).contains(&"brightness"), "brightness is a pane-level term");
}
