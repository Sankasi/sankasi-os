//! BL3958: Users pane empty-state illustration-to-action gap — source assertions. design measured 30 px between the Automatic login controls and the
//! "User Accounts" heading and asked for 16 px (space.4). The first implementation (2a1df080fe) drew the helper at y + 16, which is over the 28 px
//! Automatic login card; 3eb0ebb865 / 2a37ceb4aa put it back at y + 30, directly under the card, and the 16 px (S4) is the gap between the helper
//! line and the heading, which is what design measured (BL3971 adds 8 px under the helper). These assertions describe that final placement.

/// The helper sits just under the 28 px card (y + 30), not over it (y + 16).
#[test]
fn bl3958_helper_text_sits_under_the_card_at_y_plus_30() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("draw_text(buf, font, x + pad, y + 30, &shown, theme.token(\"muted\")"),
        "the autologin helper text is drawn at y + 30, under its 28 px card"
    );
    assert!(!src.contains("y + 16, &shown, theme.token(\"muted\")"), "and not at y + 16, over the Automatic login row");
}

/// The tooltip for a cut helper line sits where the text is.
#[test]
fn bl3958_helper_tooltip_matches_the_text() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(src.contains("add_tooltip(x + pad, y + 30,"), "the helper tooltip is at y + 30");
}

/// The 16 px (space.4, S4) of the review is the gap between the helper line and the "User Accounts" heading.
#[test]
fn bl3958_the_heading_follows_the_helper_by_s4() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("let uy = y + 30 + font.line_height().ceil() as i32 + 8 + sankasi_toolkit::spacing::S4 as i32;"),
        "the User Accounts heading starts the helper's line height, 8 px (BL3971) and S4 (16 px) under y + 30"
    );
    assert_eq!(sankasi_toolkit::spacing::S4 as i32, 16, "space.4 is 16 px");
}

/// look-and-feel.md defines space.4 as 16 px.
#[test]
fn bl3958_look_and_feel_space4_is_16px() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(src.contains("space.4") && src.contains("16"), "look-and-feel.md §6 must define space.4 as 16 px");
}

/// draw_users is the shipped path.
#[test]
fn bl3958_draw_users_exists() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(src.contains("pub(crate) fn draw_users("), "draw_users must exist as the shipped rendering path");
}

/// The helper uses the muted colour, fit_row_text for truncation, the card pad for its x and is still logged.
#[test]
fn bl3958_helper_keeps_its_muted_colour_truncation_pad_and_log() {
    let src = include_str!("../src/panels/mod.rs");
    let at = src.find("Choosing an account signs it in").expect("the helper sentence");
    let section = &src[at..at + 1400];
    assert!(section.contains("fit_row_text(font, helper"), "truncation");
    assert!(section.contains("x + pad"), "card pad for the x offset");
    assert!(section.contains("token(\"muted\")"), "muted colour");
    assert!(section.contains("users_text(helper)"), "logged for the tests");
}
