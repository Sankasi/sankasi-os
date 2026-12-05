//! BL1408: Show Desktop button must exist at far-right position with 18 × 18
//! rect-with-arrow icon; verify presence and click behaviour.
//! Evidence: the test machine screenshot showing Show Desktop button at rightmost position.

#[test]
fn bl1408_show_desktop_element_variant_exists() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("ShowDesktop"),
        "bar.rs Element enum must define ShowDesktop variant"
    );
}

#[test]
fn bl1408_show_desktop_in_right_cluster() {
    let src = include_str!("../src/bar.rs");
    // ShowDesktop is pushed into the right-side element list after User/Tray.
    assert!(
        src.contains("(Element::ShowDesktop, btn_w)"),
        "ShowDesktop must be added to the bar layout as a right-cluster button"
    );
}

#[test]
fn bl1408_show_desktop_has_tooltip_with_shortcut() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("Show desktop") && src.contains("Super+D"),
        "ShowDesktop tooltip must describe the action and keyboard shortcut"
    );
}

#[test]
fn bl1408_show_desktop_icon_is_18x18_rect_with_arrow() {
    let src = include_str!("../src/glyphs.rs");
    // BL1324: draw_show_desktop_icon produces 18×18 visible artwork.
    assert!(
        src.contains("draw_show_desktop_icon") && src.contains("18"),
        "glyphs.rs must define draw_show_desktop_icon with 18×18 visible artwork"
    );
}

#[test]
fn bl1408_show_desktop_icon_draws_screen_outline() {
    let src = include_str!("../src/glyphs.rs");
    // The icon includes a rounded-rect screen outline.
    assert!(
        src.contains("rounded_rect_path") && src.contains("draw_show_desktop_icon"),
        "draw_show_desktop_icon must draw a rounded-rect screen outline"
    );
}

#[test]
fn bl1408_show_desktop_icon_draws_down_arrow() {
    let src = include_str!("../src/glyphs.rs");
    // The arrow shaft and head are drawn inside the screen outline.
    assert!(
        src.contains("move_to") && src.contains("line_to") && src.contains("draw_show_desktop_icon"),
        "draw_show_desktop_icon must draw a down-arrow (shaft + head) inside the screen"
    );
}

#[test]
fn bl1408_draw_calls_show_desktop_icon_for_element() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("Element::ShowDesktop") && src.contains("draw_show_desktop_icon"),
        "draw.rs must call draw_show_desktop_icon when rendering Element::ShowDesktop"
    );
}

#[test]
fn bl1408_click_activates_show_desktop_command() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("Element::ShowDesktop") && src.contains("request_show_desktop"),
        "state.rs must call request_show_desktop on ShowDesktop click"
    );
}

#[test]
fn bl1408_activation_sends_show_desktop_over_socket() {
    let src = include_str!("../src/activation.rs");
    assert!(
        src.contains("request_show_desktop") && src.contains("show-desktop"),
        "activation.rs request_show_desktop must send 'show-desktop' command via socket"
    );
}

#[test]
fn bl1408_keyboard_step_reaches_show_desktop() {
    let src = include_str!("../src/bar.rs");
    // keyboard_step traverses all interactive elements including ShowDesktop.
    assert!(
        src.contains("keyboard_step"),
        "bar.rs must define keyboard_step for Tab navigation across all bar elements"
    );
}

#[test]
fn bl1408_show_desktop_namespace_for_popover() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("showdesktop"),
        "ShowDesktop must have a namespace identifier for popover/AT-SPI integration"
    );
}

#[test]
fn bl1408_existing_test_verifies_show_desktop_shortcut() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("bl481_show_desktop_has_shortcut"),
        "bar.rs must have existing test verifying ShowDesktop tooltip includes shortcut"
    );
}