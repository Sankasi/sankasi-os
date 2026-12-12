//! BL5289 (defect/04-bar-wifi): clicking the Wi-Fi status circle opens the real network popover (list, toggle, Settings link) as frosted
//! Liquid Glass, and the hover tooltip is a small frosted capsule with the liquid edge. The 2026-12-11-1732 capture showed only the tooltip
//! because the tour closed the popover again before the capture (fixed by BL5589); these tests pin the click path, the tour step and the look.
use crate::bar::{BarLayout, ClockFormat, Element, BAR_HEIGHT};
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

/// The shipped bar layout has a Wi-Fi circle, and a click at its centre is a hit on that element (the point the tour clicks).
#[test]
fn bl5289_the_wifi_circle_is_on_the_bar_and_its_click_point_hits_it() {
    let mut layout = BarLayout::new();
    layout.compute(1280.0, BAR_HEIGHT as f32, &[], "", &|s| s.len() as f32 * 7.0, 0, "us", &["us".into()], ClockFormat::TwentyFour);
    let (cx, cy) = layout.button_centre(|e| matches!(e, Element::Wifi { .. })).expect("the bar has a Wi-Fi circle");
    let hit = layout
        .elements
        .iter()
        .find(|(_, x, _, w)| cx >= *x && cx < *x + *w)
        .map(|(e, ..)| BarLayout::kind_name(e));
    assert_eq!(hit, Some("wifi"), "the click point ({cx}, {cy}) lands on the Wi-Fi circle");
}

/// The click, Enter/Space and the tour all open the WifiMenu popup (namespace sankasi-wifi-menu), which the tour waits for before the capture.
#[test]
fn bl5289_click_and_keyboard_activation_open_the_wifi_popup_the_tour_waits_for() {
    let state = include_str!("state.rs");
    assert!(state.matches("Element::Wifi { .. } => state.toggle_popup(PopupKind::WifiMenu, anchor_x)").count() >= 1, "keyboard activation opens the popup");
    assert!(state.contains("Element::Wifi { .. } => {\n                self.toggle_popup(PopupKind::WifiMenu, anchor_x);"), "a pointer click opens the popup");
    assert_eq!(crate::popup::PopupKind::WifiMenu.name(), "sankasi-wifi-menu");
    let tour = include_str!("../../../tools/pc3/screen-tour.sh");
    assert!(tour.contains("wifi) ns=sankasi-wifi-menu"), "the tour waits for the Wi-Fi popup after its click");
    let manifest = include_str!("../../../tools/pc3/tour-manifest.json");
    let at = manifest.find("\"04-bar-wifi\"").expect("manifest step");
    let step = &manifest[at..manifest[at..].find('}').map(|i| at + i).unwrap()];
    assert!(step.contains("\"action\": \"bar\"") && step.contains("\"expect\": \"popup\""), "a bar CLICK step expecting a popup, not a hover");
}

/// The popover is drawn on the Control Centre glass (translucent body, lit upper rim) with the network list, toggle and Settings link in it.
#[test]
fn bl5289_the_wifi_popover_is_frosted_glass_with_list_toggle_and_settings_link() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let scale = 2.0f32;
        let (w, h) = ((crate::status_menu::WIDTH as f32 * scale) as u32, (420.0 * scale) as u32);
        let mut empty = Pixmap::new(w, h).unwrap();
        crate::draw::draw_popup_chrome_for(&mut empty, &theme, crate::popup::PopupKind::WifiMenu.radius(), scale, "control_centre");
        let mut pm = Pixmap::new(w, h).unwrap();
        crate::draw::draw_popup_chrome_for(&mut pm, &theme, crate::popup::PopupKind::WifiMenu.radius(), scale, "control_centre");
        let mut text = crate::text::TextRenderer::new(13.0);
        let system = crate::dbus::SystemStatus { wifi_adapter: true, wifi_on: true, connectivity: crate::bar::ConnectivityState::Connected, ..Default::default() };
        let networks: Vec<(String, u8, String, bool)> = vec![("HomeNetwork".into(), 85, "WPA2".into(), true), ("Office_5G".into(), 70, "WPA3".into(), false)];
        crate::draw::draw_wifi_menu_popup_with_networks_for_test(&mut pm, &mut text, &theme, &system, &networks, scale);
        // frosted: the body between content is translucent, not an opaque slab (the compositor frosts what lies behind it)
        let body = empty.pixel(w / 2, h - 8).unwrap();
        assert!(body.alpha() > 40 && body.alpha() < 255, "dark={dark}: a frosted body, alpha {}", body.alpha());
        // content: the list, toggle and link add ink on top of the chrome
        let changed = pm.pixels().iter().zip(empty.pixels()).filter(|(a, b)| a != b).count();
        assert!(changed > 3000, "dark={dark}: heading, rows, switch and Settings link are drawn ({changed} px changed)");
    }
}

/// The tooltip is a small frosted capsule: round ends, translucent body, lit upper rim, text inset from the ends.
#[test]
fn bl5289_the_network_tooltip_is_a_small_frosted_capsule() {
    for theme in [Theme::dark(), Theme::light()] {
        let (_, width, pm) = crate::network_tooltip::render("No internet connection", 1280, 2.0, &theme);
        assert!(width < 240 && pm.height() == 48, "a small capsule: {width} x {}", pm.height());
        assert_eq!(pm.pixel(0, 0).unwrap().alpha(), 0, "round end");
        let body = pm.pixel(10, pm.height() / 2).unwrap();
        assert!(body.alpha() >= 200 && body.alpha() < 255, "frosted, readable: {}", body.alpha());
    }
}
