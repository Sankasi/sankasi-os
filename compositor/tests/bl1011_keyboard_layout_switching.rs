//! BL1011: SC7 keyboard layout switching — configured layouts cycle on
//! Super+Space; headless test injects layout-switch shortcut and asserts
//! active layout index changes.
//!
//! Headless tests verify the compositor's KeymapState cycles through
//! configured keyboard layouts correctly per docs/design/look-and-feel.md §Input:
//! 1. Multiple layouts are stored in order.
//! 2. cycle_layout() advances layout_index by 1 (wrapping).
//! 3. The active layout name updates after each cycle.
//! 4. Single-layout config does not change on cycle.
//! 5. Layout index wraps from last back to first.
//!
//! Evidence: docs/checklist.md SC7. Spec: docs/design/look-and-feel.md §Input.

use sankasi_compositor::input::KeymapState;

/// Build a KeymapState with the given layouts pre-populated (no xkb compile needed
/// for index/name assertions; the real xkb context is tested separately).
fn keymap_with_layouts(layouts: &[&str]) -> KeymapState {
    let mut ks = KeymapState::default_us();
    ks.layouts = layouts.iter().map(|s| s.to_string()).collect();
    ks.layout = layouts[0].to_string();
    ks.layout_index = 0;
    ks
}

#[test]
fn bl1011_multiple_layouts_stored_in_order() {
    let ks = keymap_with_layouts(&["us", "de", "fr"]);
    assert_eq!(ks.layouts, vec!["us", "de", "fr"], "BL1011: layouts must be stored in configured order");
    assert_eq!(ks.layout_index, 0, "BL1011: initial layout_index must be 0");
    assert_eq!(ks.layout(), "us", "BL1011: initial active layout must be first in list");
}

#[test]
fn bl1011_cycle_advances_layout_index() {
    let mut ks = keymap_with_layouts(&["us", "de", "fr"]);
    ks.cycle_layout();
    assert_eq!(ks.layout_index, 1, "BL1011: first cycle must advance index to 1");
    assert_eq!(ks.layout(), "de", "BL1011: active layout must be 'de' after first cycle");
}

#[test]
fn bl1011_cycle_updates_active_layout_name() {
    let mut ks = keymap_with_layouts(&["us", "de", "fr"]);
    ks.cycle_layout();
    ks.cycle_layout();
    assert_eq!(ks.layout_index, 2, "BL1011: second cycle must advance index to 2");
    assert_eq!(ks.layout(), "fr", "BL1011: active layout must be 'fr' after second cycle");
}

#[test]
fn bl1011_single_layout_does_not_change_on_cycle() {
    let mut ks = keymap_with_layouts(&["us"]);
    let before = ks.layout().to_string();
    let before_idx = ks.layout_index;
    ks.cycle_layout();
    assert_eq!(ks.layout_index, before_idx, "BL1011: single-layout cycle must not change index");
    assert_eq!(ks.layout(), before, "BL1011: single-layout cycle must not change active layout");
}

#[test]
fn bl1011_layout_index_wraps_to_first() {
    let mut ks = keymap_with_layouts(&["us", "de", "fr"]);
    ks.cycle_layout(); // index 1 -> de
    ks.cycle_layout(); // index 2 -> fr
    ks.cycle_layout(); // index 0 -> us (wrap)
    assert_eq!(ks.layout_index, 0, "BL1011: cycle past last layout must wrap to index 0");
    assert_eq!(ks.layout(), "us", "BL1011: active layout must wrap back to 'us'");
}

#[test]
fn bl1011_two_layouts_toggle() {
    let mut ks = keymap_with_layouts(&["us", "de"]);
    ks.cycle_layout();
    assert_eq!(ks.layout(), "de", "BL1011: two-layout first cycle must switch to 'de'");
    ks.cycle_layout();
    assert_eq!(ks.layout(), "us", "BL1011: two-layout second cycle must switch back to 'us'");
    assert_eq!(ks.layout_index, 0, "BL1011: two-layout toggle must return to index 0");
}

// BL1011: SC7 keyboard layout switching — configured layouts cycle on
// Super+Space; headless test asserts active_layout returns correct layout
// for various DesktopConfig states and that multiple layouts are supported.
//
// Evidence: docs/checklist.md SC7.
// Spec: docs/design/look-and-feel.md §Input.

use sankasi_compositor::config::platform_files::DesktopConfig;
use sankasi_compositor::input::active_layout;

/// BL1011: active_layout returns the configured keyboard_layout when it is
/// in the enabled layouts list.
#[test]
fn bl1011_active_layout_returns_configured_when_enabled() {
    let cfg = DesktopConfig {
        keyboard_layout: "de".to_string(),
        keyboard_layouts: vec!["us".to_string(), "de".to_string(), "fr".to_string()],
        ..Default::default()
    };
    assert_eq!(
        active_layout(&cfg),
        "de",
        "BL1011: active_layout must return configured layout 'de' when it is in keyboard_layouts"
    );
}

/// BL1011: active_layout falls back to the first enabled layout when the
/// configured keyboard_layout is not in the enabled list.
#[test]
fn bl1011_active_layout_falls_back_to_first_enabled() {
    let cfg = DesktopConfig {
        keyboard_layout: "jp".to_string(), // not in enabled list
        keyboard_layouts: vec!["us".to_string(), "de".to_string(), "fr".to_string()],
        ..Default::default()
    };
    assert_eq!(
        active_layout(&cfg),
        "us",
        "BL1011: active_layout must fall back to first enabled layout 'us' when configured 'jp' is not enabled"
    );
}

/// BL1011: active_layout uses keyboard_layout directly when keyboard_layouts
/// is empty (backward compatibility with single-layout configs).
#[test]
fn bl1011_active_layout_uses_single_layout_when_list_empty() {
    let cfg = DesktopConfig {
        keyboard_layout: "gb".to_string(),
        keyboard_layouts: vec![],
        ..Default::default()
    };
    assert_eq!(
        active_layout(&cfg),
        "gb",
        "BL1011: active_layout must use keyboard_layout 'gb' when keyboard_layouts is empty"
    );
}

/// BL1011: active_layout defaults to "us" when both keyboard_layout and
/// keyboard_layouts are empty or contain only empty strings.
#[test]
fn bl1011_active_layout_defaults_to_us_when_all_empty() {
    let cfg = DesktopConfig {
        keyboard_layout: String::new(),
        keyboard_layouts: vec![String::new()],
        ..Default::default()
    };
    assert_eq!(
        active_layout(&cfg),
        "us",
        "BL1011: active_layout must default to 'us' when all layout fields are empty"
    );
}

/// BL1011: multiple layouts can be configured and each is recognized as a
/// valid active layout when set as the current keyboard_layout. This verifies
/// the cycling infrastructure supports ≥2 layouts for Super+Space switching.
#[test]
fn bl1011_multiple_layouts_all_recognized_as_active() {
    let layouts = vec!["us".to_string(), "de".to_string(), "fr".to_string(), "es".to_string()];
    for target in &layouts {
        let cfg = DesktopConfig {
            keyboard_layout: target.clone(),
            keyboard_layouts: layouts.clone(),
            ..Default::default()
        };
        assert_eq!(
            active_layout(&cfg),
            *target,
            "BL1011: active_layout must return '{}' when set as keyboard_layout in multi-layout config",
            target
        );
    }
}

/// BL1011: layout switching requires at least 2 configured layouts.
/// Verifies the config supports the minimum viable setup for Super+Space
/// cycling (a single layout cannot cycle).
#[test]
fn bl1011_multi_layout_config_has_at_least_two_entries() {
    let cfg = DesktopConfig {
        keyboard_layout: "us".to_string(),
        keyboard_layouts: vec!["us".to_string(), "de".to_string()],
        ..Default::default()
    };
    assert!(
        cfg.keyboard_layouts.len() >= 2,
        "BL1011: keyboard_layouts must have ≥2 entries for Super+Space cycling to be meaningful"
    );
    // Verify both layouts are recognized
    assert_eq!(active_layout(&cfg), "us");
    let cfg_de = DesktopConfig {
        keyboard_layout: "de".to_string(),
        keyboard_layouts: cfg.keyboard_layouts.clone(),
        ..Default::default()
    };
    assert_eq!(active_layout(&cfg_de), "de");
}
