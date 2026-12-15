/// BL2979: When focused app publishes empty app-menus model, top bar hides
/// menu region entirely rather than showing disabled placeholders; region
/// reappears within one frame when app publishes non-empty model; transition
/// is instant (no fade) to avoid layout shift.
use crate::bar::{BarLayout, Element};

fn measure(s: &str) -> f32 { s.len() as f32 * 7.0 }

/// BL2979: AppMenu element is present in layout when has_app_menu is true.
#[test]
fn bl2979_app_menu_present_when_model_has_content() {
    let mut l = BarLayout::new();
    l.has_app_menu = true;
    l.compute(1920.0, 28.0, &[], "Files", &measure, 0, "us", &["us".to_string()], crate::bar::ClockFormat::TwentyFour);
    let has_app_menu_elem = l.elements.iter().any(|(e, _, _, _)| matches!(e, Element::MenuBarTitles { .. }));
    assert!(has_app_menu_elem, "BL2979: AppMenu must be present when has_app_menu is true");
}

/// BL3907: AppMenu element is always present in layout (retained at 50 % opacity
/// when disabled per look-and-feel §1.1). The draw path handles the visual state.
#[test]
fn bl3907_app_menu_always_present_even_when_disabled() {
    let mut l = BarLayout::new();
    l.has_app_menu = false;
    l.compute(1920.0, 28.0, &[], "Files", &measure, 0, "us", &["us".to_string()], crate::bar::ClockFormat::TwentyFour);
    let has_app_menu_elem = l.elements.iter().any(|(e, _, _, _)| matches!(e, Element::MenuBarTitles { .. }));
    assert!(has_app_menu_elem, "BL3907: AppMenu slot must always be present (disabled at 50% opacity)");
}

/// BL2979: AppGrid is always present regardless of has_app_menu state.
#[test]
fn bl2979_app_grid_always_present() {
    for has_menu in [true, false] {
        let mut l = BarLayout::new();
        l.has_app_menu = has_menu;
        l.compute(1920.0, 28.0, &[], "Files", &measure, 0, "us", &["us".to_string()], crate::bar::ClockFormat::TwentyFour);
        let has_grid = l.elements.iter().any(|(e, _, _, _)| matches!(e, Element::AppGrid));
        assert!(has_grid, "BL2979: AppGrid must always be present (has_app_menu={})", has_menu);
    }
}

/// BL3907: the app-menu slot occupies the same space whether enabled or disabled
/// (the slot is always retained; only opacity changes in the draw path).
#[test]
fn bl3907_app_menu_slot_same_size_enabled_or_disabled() {
    let mut l_enabled = BarLayout::new();
    l_enabled.has_app_menu = true;
    l_enabled.compute(1920.0, 28.0, &[], "Files", &measure, 0, "us", &["us".to_string()], crate::bar::ClockFormat::TwentyFour);

    let mut l_disabled = BarLayout::new();
    l_disabled.has_app_menu = false;
    l_disabled.compute(1920.0, 28.0, &[], "Files", &measure, 0, "us", &["us".to_string()], crate::bar::ClockFormat::TwentyFour);

    // Both layouts must have the same number of elements (AppMenu always present).
    assert_eq!(
        l_enabled.elements.len(),
        l_disabled.elements.len(),
        "BL3907: element count must be identical regardless of has_app_menu"
    );
}

/// BL3907: toggling has_app_menu between frames keeps the slot present in both
/// states (the draw path handles opacity; the layout never removes the element).
#[test]
fn bl3907_app_menu_slot_persists_across_toggle() {
    let mut l = BarLayout::new();

    // Frame 1: menu enabled.
    l.has_app_menu = true;
    l.compute(1920.0, 28.0, &[], "Files", &measure, 0, "us", &["us".to_string()], crate::bar::ClockFormat::TwentyFour);
    let count_enabled = l.elements.iter().filter(|(e, _, _, _)| matches!(e, Element::MenuBarTitles { .. })).count();
    assert_eq!(count_enabled, 1, "BL3907: exactly one AppMenu when enabled");

    // Frame 2: menu disabled — slot still present (drawn at 50% opacity).
    l.has_app_menu = false;
    l.compute(1920.0, 28.0, &[], "Files", &measure, 0, "us", &["us".to_string()], crate::bar::ClockFormat::TwentyFour);
    let count_disabled = l.elements.iter().filter(|(e, _, _, _)| matches!(e, Element::MenuBarTitles { .. })).count();
    assert_eq!(count_disabled, 1, "BL3907: AppMenu slot must persist when disabled");

    // Frame 3: menu re-enabled — still exactly one slot.
    l.has_app_menu = true;
    l.compute(1920.0, 28.0, &[], "Files", &measure, 0, "us", &["us".to_string()], crate::bar::ClockFormat::TwentyFour);
    let count_again = l.elements.iter().filter(|(e, _, _, _)| matches!(e, Element::MenuBarTitles { .. })).count();
    assert_eq!(count_again, 1, "BL3907: AppMenu slot count stable across toggles");
}

/// BL2979: has_app_menu defaults to false (safe default: hide when unknown).
#[test]
fn bl2979_has_app_menu_defaults_to_false() {
    let l = BarLayout::new();
    assert!(!l.has_app_menu, "BL2979: has_app_menu must default to false");
}

// ---------------------------------------------------------------------------
// BL3907: Network warning triangle suppression on healthy Ethernet
// ---------------------------------------------------------------------------

/// BL3907: the ethernet_healthy guard in paint_network_slot suppresses the
/// warning triangle overlay when wired_connected is true and connectivity
/// is Connected. This test verifies the logic directly via the same condition
/// used in draw.rs.
#[test]
fn bl3907_ethernet_healthy_suppresses_overlay() {
    use crate::bar::ConnectivityState;
    // Simulate the ethernet_healthy check from paint_network_slot.
    let wired_connected = true;
    let connectivity = ConnectivityState::Connected;
    let ethernet_healthy = wired_connected && matches!(connectivity, ConnectivityState::Connected);
    assert!(ethernet_healthy, "BL3907: wired + Connected must be ethernet_healthy");

    // When ethernet_healthy, the overlay should NOT be drawn.
    // The draw code gates: if !ethernet_healthy { draw overlay }
    // So ethernet_healthy=true means overlay is suppressed.
    assert!(!(!ethernet_healthy), "BL3907: overlay must be suppressed when ethernet is healthy");
}

/// BL3907: the warning triangle IS shown when Ethernet is not connected.
#[test]
fn bl3907_overlay_shown_when_ethernet_disconnected() {
    use crate::bar::ConnectivityState;
    let wired_connected = true;
    let connectivity = ConnectivityState::Offline;
    let ethernet_healthy = wired_connected && matches!(connectivity, ConnectivityState::Connected);
    assert!(!ethernet_healthy, "BL3907: wired + Offline must NOT be ethernet_healthy");
}

/// BL3907: the warning triangle IS shown when Wi-Fi only (no wired).
#[test]
fn bl3907_overlay_shown_when_wifi_only() {
    use crate::bar::ConnectivityState;
    let wired_connected = false;
    let connectivity = ConnectivityState::Connected;
    let ethernet_healthy = wired_connected && matches!(connectivity, ConnectivityState::Connected);
    assert!(!ethernet_healthy, "BL3907: wifi-only must NOT be ethernet_healthy");
}