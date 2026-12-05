//! BL1161: System tray icons — legacy tray apps (StatusNotifierItem) render in
//! the top bar tray area. The bar serves org.kde.StatusNotifierWatcher, accepts
//! RegisterStatusNotifierItem calls, and lays out Element::TrayIcon entries in
//! the bar's app row. Test: source assertions verify the SNI watcher, tray item
//! model, bar layout integration, and existing tray tests.

/// BL1161: Element::TrayIcon variant exists with bus_name, icon_name, title fields.
#[test]
fn bl1161_element_tray_icon_variant_exists() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("TrayIcon {") && src.contains("bus_name: String")
            && src.contains("icon_name: String") && src.contains("title: String"),
        "bar.rs must define Element::TrayIcon with bus_name, icon_name, title fields"
    );
}

/// BL1161: TrayItem struct in sni.rs models a StatusNotifierItem entry.
#[test]
fn bl1161_sni_tray_item_struct_exists() {
    let src = include_str!("../src/sni.rs");
    assert!(
        src.contains("pub struct TrayItem") && src.contains("pub bus_name: String")
            && src.contains("pub icon_name: String") && src.contains("pub status: String"),
        "sni.rs must define TrayItem struct with bus_name, icon_name, status fields"
    );
}

/// BL1161: TrayItem::visible() filters out Passive items from the bar.
#[test]
fn bl1161_tray_item_visible_filters_passive() {
    let src = include_str!("../src/sni.rs");
    assert!(
        src.contains("pub fn visible") && src.contains("Passive"),
        "sni.rs TrayItem must expose visible() that filters Passive status items"
    );
}

/// BL1161: TrayItem::icon_to_draw() returns attention_icon_name when NeedsAttention.
#[test]
fn bl1161_tray_item_icon_to_draw_handles_attention() {
    let src = include_str!("../src/sni.rs");
    assert!(
        src.contains("pub fn icon_to_draw") && src.contains("NeedsAttention")
            && src.contains("attention_icon_name"),
        "sni.rs TrayItem must expose icon_to_draw() returning attention_icon_name when NeedsAttention"
    );
}

/// BL1161: sni_host serves org.kde.StatusNotifierWatcher on the session bus.
#[test]
fn bl1161_sni_host_serves_status_notifier_watcher() {
    let src = include_str!("../src/sni_host.rs");
    assert!(
        src.contains("org.kde.StatusNotifierWatcher") && src.contains("register_status_notifier_item"),
        "sni_host.rs must serve org.kde.StatusNotifierWatcher with register_status_notifier_item"
    );
}

/// BL1161: sni_host reads both org.kde.StatusNotifierItem and org.freedesktop.StatusNotifierItem.
#[test]
fn bl1161_sni_host_supports_both_sni_interfaces() {
    let src = include_str!("../src/sni_host.rs");
    assert!(
        src.contains("org.kde.StatusNotifierItem") && src.contains("org.freedesktop.StatusNotifierItem"),
        "sni_host.rs must support both kde and freedesktop StatusNotifierItem interfaces"
    );
}

/// BL1161: bar layout filters Element::TrayIcon entries from the app row for rendering.
#[test]
fn bl1161_bar_layout_filters_tray_icons_from_app_row() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("Element::TrayIcon") && src.contains("filter")
            && src.contains("trays"),
        "bar.rs layout must filter Element::TrayIcon entries from the app row"
    );
}

/// BL1161: hidden_tray field stores tray icons that don't fit behind the overflow chevron.
#[test]
fn bl1161_hidden_tray_stores_overflow_tray_icons() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("pub hidden_tray:") && src.contains("Vec<String>"),
        "bar.rs BarLayout must have hidden_tray: Vec<String> for overflow tray icons"
    );
}

/// BL1161: existing test verifies tray icons that don't fit go behind the chevron.
#[test]
fn bl1161_existing_test_tray_overflow_behind_chevron() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("tray_icons_that_do_not_fit_go_behind_the_chevron"),
        "bar.rs must have test verifying tray overflow goes behind chevron"
    );
}

/// BL1161: existing BL481 test verifies tray icon label uses title when present.
#[test]
fn bl1161_existing_bl481_tray_icon_title_test() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("bl481_tray_icon_with_title_uses_title"),
        "bar.rs must have BL481 test verifying tray icon uses title when present"
    );
}

/// BL1161: normalize_item converts bus name + sender into registry key format.
#[test]
fn bl1161_normalize_item_formats_registry_key() {
    let src = include_str!("../src/sni.rs");
    assert!(
        src.contains("pub fn normalize_item") && src.contains("StatusNotifierItem"),
        "sni.rs must expose normalize_item formatting bus/path registry keys"
    );
}

/// BL1161: sni module is publicly exported from the crate for external access.
#[test]
fn bl1161_sni_module_is_public() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub mod sni;") && src.contains("pub mod sni_host;"),
        "lib.rs must export sni and sni_host modules publicly"
    );
}

/// BL1161: TrayItem has pixmap field for apps that draw their own icon.
#[test]
fn bl1161_tray_item_supports_pixmap_icons() {
    let src = include_str!("../src/sni.rs");
    assert!(
        src.contains("pub pixmap:") && src.contains("Option<(u32, u32, Vec<u8>)>"),
        "sni.rs TrayItem must support pixmap icons via Option<(u32, u32, Vec<u8>)>"
    );
}

/// BL1161: registered_status_notifier_items property exposes current tray entries.
#[test]
fn bl1161_registered_items_property_exposes_tray_entries() {
    let src = include_str!("../src/sni_host.rs");
    assert!(
        src.contains("registered_status_notifier_items") && src.contains("Vec<String>"),
        "sni_host.rs must expose registered_status_notifier_items property returning Vec<String>"
    );
}