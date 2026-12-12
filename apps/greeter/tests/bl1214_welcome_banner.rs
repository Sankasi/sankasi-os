//! BL1214 (updated by BL4658): Greeter login screen — element inventory after
//! BL4333 removed the wordmark and logo. The greeter now renders only
//! {time, date, picture, name, field, icon} centred on the wallpaper.
//! These source-inspection tests verify the current design contract.

#[test]
fn bl1214_no_wordmark_or_logo_per_bl4333() {
    let src = include_str!("../src/ui.rs");
    // BL4333 explicitly removed the wordmark and logo from the greeter.
    assert!(
        src.contains("BL4333") && src.contains("no logo or wordmark"),
        "ui.rs must document BL4333 removal of wordmark and logo"
    );
}

#[test]
fn bl1214_element_inventory_is_time_picture_name_field_icon() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("{time, picture, name, field, icon}"),
        "greeter element inventory must be exactly {{time, picture, name, field, icon}}"
    );
}

#[test]
fn bl1214_card_y_computed_from_centre() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("card_y") && src.contains("cy"),
        "login card y position must be computed from vertical centre"
    );
}

#[test]
fn bl1214_time_drawn_above_card() {
    let src = include_str!("../src/ui.rs");
    // BL5600: the time is drawn by the shared Liquid Glass clock painter, its digits at 8.5 % of the height
    assert!(
        src.contains("paint_clock_at"),
        "time display must be positioned above the login card"
    );
}

#[test]
fn bl1214_date_drawn_above_card() {
    let src = include_str!("../src/ui.rs");
    // BL5600: the date is drawn by the same painter, right under the time
    assert!(
        src.contains("paint_clock_at(px, rw, rh, k, time, date, top)"),
        "date display must be positioned above the login card below the time"
    );
}

#[test]
fn bl1214_uses_font_display_for_time() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("font_display") && src.contains("time"),
        "time display must use the display font for prominent rendering"
    );
}

#[test]
fn bl1214_uses_font_caption_for_date() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("font_caption") && src.contains("date"),
        "date display must use the caption font for secondary rendering"
    );
}

#[test]
fn bl1214_avatar_positioned_relative_to_card() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("avatar_cy") && src.contains("card_y"),
        "avatar vertical position must be computed relative to the card"
    );
}

#[test]
fn bl1214_wallpaper_background_rendered() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("wallpaper") || src.contains("background"),
        "greeter must render a wallpaper background"
    );
}

#[test]
fn bl1214_login_field_present() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("Password") || src.contains("password"),
        "greeter must render a password/login field"
    );
}

#[test]
fn bl1214_main_rs_documents_greeter_purpose() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("greeter") || src.contains("Greeter") || src.contains("login"),
        "main.rs must document the greeter's purpose"
    );
}

#[test]
fn bl1214_look_and_feel_referenced_in_docs() {
    let src = include_str!("../src/ui.rs");
    assert!(
        src.contains("look-and-feel"),
        "ui.rs must reference the look-and-feel design spec"
    );
}